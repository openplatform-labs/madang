//! How far a line has got. All of it follows from the deliveries and the invoices, so it is right however these came
//! about.

use super::{ITEM, MODEL, is_by_amount};
use crate::{billing, order};
use app_base::unit;
use app_stock::plan::Trips;
use mbase::{Dec, Error, Res, Round};
use mkernel::*;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    let count = |label: &str| decimal(label).digits(4).stored();
    b.extend(MODEL)
        .field(
            "served",
            decimal("마친 수량")
                .digits(4)
                .readonly()
                .no_copy()
                .help("서비스에서 이미 한 만큼입니다. '마친 수량 적기'로 적습니다."),
        )
        .field(
            "delivered",
            count("출고함").help("나간 수량에서 돌아온 수량을 뺀 것입니다."),
        )
        .field("returned", count("반품"))
        .field(
            "planned",
            count("출고 예정").help("창고에서 준비하고 있는 수량입니다."),
        )
        .field(
            "missing",
            count("출고 계획 없음").help("주문했지만 나가지도 않았고 출고 예정도 없는 수량입니다."),
        )
        .compute_reading(
            &["delivered", "returned", "planned", "missing"],
            delivery,
            &[
                "kind",
                "is_goods",
                "quantity",
                "unit_id",
                "product_id",
                "served",
                "state",
                "move_ids.state",
                "move_ids.done",
                "move_ids.needed",
                "move_ids.return_of_id",
            ],
            &["product_id.unit_id", unit::MODEL],
        )
        .field(
            "invoiced",
            count("청구함").help("취소하지 않은 송장의 수량입니다. 초안도 셉니다."),
        )
        .compute_reading(
            &["invoiced"],
            invoiced,
            &[
                "unit_id",
                "invoice_rule",
                "item_ids.quantity",
                "item_ids.unit_id",
                "item_ids.state",
                "item_ids.move_kind",
            ],
            unit::READS,
        )
        .constraint(&["invoiced"], keep_refunds_below)
        .field(
            "expected",
            count("모두 청구할 수량")
                .help("주문이 끝나면 청구하게 될 수량입니다. 돌아온 물건은 뺍니다."),
        )
        .compute(
            &["expected"],
            expected,
            &[
                "kind",
                "is_goods",
                "invoice_rule",
                "quantity",
                "delivered",
                "returned",
            ],
        )
        .field(
            "to_invoice",
            count("청구할 수량").help("0보다 작으면 환불할 수량입니다."),
        )
        .compute(
            &["to_invoice"],
            to_invoice,
            &[
                "kind",
                "state",
                "order_id.is_closed",
                "invoice_rule",
                "quantity",
                "delivered",
                "invoiced",
            ],
        )
        .done()
}

fn delivery(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut figures = [Dec::ZERO; 4];
        if tx.flag(MODEL, *id, "is_goods")? {
            figures = of_goods(tx, *id)?;
        } else if tx.text(MODEL, *id, "kind")? == ITEM {
            figures = [
                tx.dec(MODEL, *id, "served")?,
                Dec::ZERO,
                Dec::ZERO,
                Dec::ZERO,
            ];
        }
        for (name, figure) in ["delivered", "returned", "planned", "missing"]
            .iter()
            .zip(figures)
        {
            tx.assign(MODEL, *id, name, figure)?;
        }
    }
    Ok(())
}

/// Gone and stayed, come back, planned, and neither gone nor planned. In the unit of the line.
fn of_goods(tx: &mut Tx, id: i64) -> Res<[Dec; 4]> {
    let moves = tx.links(MODEL, id, "move_ids")?;
    let trips = Trips::of(tx, &moves)?;
    let (sent, planned) = (trips.sent, trips.planned);
    let (Some(from), Some(to)) = (
        tx.link(MODEL, id, "product_id.unit_id")?,
        tx.link(MODEL, id, "unit_id")?,
    ) else {
        return Ok([Dec::ZERO; 4]);
    };
    let quantity = tx.dec(MODEL, id, "quantity")?;
    let wanted = unit::convert(tx, quantity, to, from, Round::HalfUp)?;
    let in_line = |tx: &mut Tx, amount: Dec| -> Res<Dec> {
        // Twelve pieces are one box exactly, also if a piece is only 0.0833 of it.
        if amount == wanted && !amount.is_zero() {
            return Ok(quantity);
        }
        in_unit(tx, amount, from, to, Round::HalfUp)
    };
    let sent_here = in_line(tx, sent)?;
    let kept = in_line(tx, sent.sub(trips.back)?)?;
    let planned_here = in_line(tx, planned.add(trips.again)?)?;
    let is_order = tx.text(MODEL, id, "state")? == order::CONFIRMED;
    let missing = wanted.sub(sent)?.sub(planned)?;
    let missing = if !is_order || !missing.is_positive() {
        Dec::ZERO
    } else if missing == wanted {
        quantity
    } else {
        in_unit(tx, missing, from, to, Round::Up)?
    };
    Ok([kept, sent_here.sub(kept)?, planned_here, missing])
}

/// A quantity in another unit, as exactly as a line can say it. The step of the unit is for what people order: if nine
/// pieces went, that is 0.75 of a box and not one.
pub(crate) fn in_unit(tx: &mut Tx, quantity: Dec, from: i64, to: i64, mode: Round) -> Res<Dec> {
    let step = Dec::ONE.div(Dec::from(10_000))?;
    let (from, to) = (unit::of(tx, from)?, unit::of(tx, to)?);
    mcalc::unit::convert(quantity, &from, &to, step, mode)
}

fn invoiced(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut sum = Dec::ZERO;
        if !is_by_amount(tx, *id)? {
            for item in tx.links(MODEL, *id, "item_ids")? {
                sum = sum.add(billing::quantity_of(tx, item, *id)?)?;
            }
        }
        tx.assign(MODEL, *id, "invoiced", sum)?;
    }
    Ok(())
}

fn keep_refunds_below(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.dec(MODEL, *id, "invoiced")?.is_negative() {
            return Err(too_much_back(tx, *id)?);
        }
    }
    Ok(())
}

pub(super) fn too_much_back(tx: &mut Tx, id: i64) -> Res<Error> {
    let what = billing::title(tx, id)?;
    Ok(Error::Invalid(format!(
        "'{what}'은(는) 청구한 것보다 많이 환불하게 됩니다. 환불을 먼저 고치거나 취소하십시오."
    )))
}

/// What has come back is not sent again, so nobody will pay for it.
fn expected(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut expected = Dec::ZERO;
        if tx.text(MODEL, *id, "kind")? == ITEM {
            expected = tx.dec(MODEL, *id, "quantity")?;
            let by_delivery = tx.text(MODEL, *id, "invoice_rule")? != "ordered";
            if by_delivery && tx.flag(MODEL, *id, "is_goods")? {
                let returned = tx.dec(MODEL, *id, "returned")?;
                let delivered = tx.dec(MODEL, *id, "delivered")?;
                expected = expected.sub(returned)?.max(delivered);
            }
        }
        tx.assign(MODEL, *id, "expected", expected)?;
    }
    Ok(())
}

fn to_invoice(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_order = tx.text(MODEL, *id, "state")? == order::CONFIRMED;
        let is_item = tx.text(MODEL, *id, "kind")? == ITEM;
        let mut open = Dec::ZERO;
        if is_order
            && is_item
            && !is_by_amount(tx, *id)?
            && !tx.flag(MODEL, *id, "order_id.is_closed")?
        {
            let by = if tx.text(MODEL, *id, "invoice_rule")? == "ordered" {
                "quantity"
            } else {
                "delivered"
            };
            open = tx
                .dec(MODEL, *id, by)?
                .sub(tx.dec(MODEL, *id, "invoiced")?)?;
        }
        tx.assign(MODEL, *id, "to_invoice", open)?;
    }
    Ok(())
}
