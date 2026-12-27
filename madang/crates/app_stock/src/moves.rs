//! The lines of transfers: how much of a product is to go where, and how much went.

use crate::{MANAGER, USER, line, location, lot, quant, refuse, reserve, state, steps, transfer};
use app_base::{limit, product, unit};
use mbase::{Dec, Res, Round};
use mkernel::*;

pub const MODEL: &str = "stock.move";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "입출고 품목")
        .field(
            "transfer_id",
            many2one("입출고", transfer::MODEL).on_delete_cascade(),
        )
        .field("sequence", integer("순서").default(10))
        .field(
            "product_id",
            many2one("상품", product::MODEL)
                .required()
                .limit_to(field("type").eq("goods")),
        )
        .field("quantity", decimal("수량").required().default(Dec::ONE))
        .field(
            "unit_id",
            many2one("단위", unit::MODEL)
                .required()
                .on_delete_restrict()
                .compute(usual_unit, &["product_id.unit_id"])
                .stored()
                .editable()
                .limit_to(unit::like("product_id.unit_id")),
        )
        .field(
            "product_unit_id",
            related("재고 단위", "product_id.unit_id").stored(),
        )
        .field(
            "needed",
            decimal("필요")
                .compute(needed, &["quantity", "unit_id", "product_id.unit_id"])
                .reads(unit::READS)
                .stored()
                .help("재고 단위로 바꾼 수량입니다."),
        )
        .field(
            "reserved",
            decimal("예약")
                .compute(sum_reserved, &["line_ids.reserved"])
                .stored(),
        )
        .field(
            "done",
            decimal("처리")
                .compute(sum_done, &["line_ids.done"])
                .stored(),
        )
        .field(
            "state",
            choice("상태", &state::LABELS)
                .default("draft")
                .readonly()
                .indexed(),
        )
        .field("source_id", place("출발 위치"))
        .field("target_id", place("도착 위치"))
        .compute(
            &["source_id", "target_id"],
            places,
            &["transfer_id.source_id", "transfer_id.target_id"],
        )
        .field(
            "company_id",
            many2one("회사", "res.company")
                .compute(company, &["transfer_id.company_id"])
                .stored()
                .editable(),
        )
        .field("kind", related("종류", "transfer_id.kind").stored())
        .field(
            "partner_id",
            related("거래처", "transfer_id.partner_id").stored(),
        )
        .field("date", related("예정일", "transfer_id.date").stored())
        .field("done_date", date("완료일").readonly().no_copy())
        .field(
            "unit_cost",
            decimal("원가")
                .compute(usual_cost, &["product_id"])
                .reads(&["product_id.cost"])
                .stored()
                .editable()
                .groups(&[MANAGER])
                .help(
                    "회사 통화로, 재고 단위 하나의 값입니다. 입고하면 이 값으로 원가를 셈합니다.",
                ),
        )
        .field(
            "is_amount_given",
            boolean("금액을 정함")
                .readonly()
                .no_copy()
                .groups(&[MANAGER]),
        )
        .field(
            "given_amount",
            decimal("정한 금액")
                .readonly()
                .no_copy()
                .groups(&[MANAGER])
                .help(
                    "회사 통화로, 이 품목 모두의 값입니다. 물건을 들여오는 업무가 정하면 원가 대신 이 금액으로 셈합니다.",
                ),
        )
        .field(
            "return_of_id",
            many2one("원래 품목", MODEL)
                .on_delete_restrict()
                .readonly()
                .carried(),
        )
        .field("line_ids", one2many("내역", line::MODEL, "move_id"))
        .field(
            "available",
            decimal("가용")
                .compute(available, &["product_id", "source_id"])
                .help("출발 위치에 있고 아무도 예약하지 않은 수량입니다."),
        )
        .field("label", related("이름", "product_id.label").stored())
        .title("label")
        .order("transfer_id, sequence, id")
        .search_by(&["product_id.label", "product_id.barcode", "transfer_id.name"])
        .constraint(&["needed", "product_id.tracking"], check_quantity)
        .constraint(&["product_id.type"], check_goods)
        .constraint(&["unit_cost"], check_cost)
        .on_create(join)
        .on_change(&["product_id"], keep_product)
        .on_change(&["quantity", "unit_id"], follow_needed)
        .on_delete(keep_confirmed)
        .permit(USER, "r", Domain::All)
        .permit(USER, "c", field("state").is_in(state::UNFINISHED))
        .permit(USER, "ud", field("state").eq("draft"))
        .restrict("crud", in_my_companies())
        .done()?;
    b.extend(MODEL)
        .field("return_ids", one2many("반품", MODEL, "return_of_id"))
        .done()?;
    b.extend(transfer::MODEL)
        .field("move_ids", one2many("품목", MODEL, "transfer_id").copy())
        .field(
            "summary",
            text("내용").compute(summary, &["move_ids.product_id.full_name"]),
        )
        .field(
            "is_converted",
            boolean("다른 단위로 적음").compute(
                is_converted,
                &["move_ids.unit_id", "move_ids.product_unit_id"],
            ),
        )
        .field(
            "brief",
            text("거래처와 내용").compute(brief, &["partner_id.label", "summary"]),
        )
        .done()
}

/// The lines of a transfer that are in one of these states.
pub(crate) fn of(tx: &mut Tx, transfer: i64, states: &[&str]) -> Res<Vec<i64>> {
    let mut found = Vec::new();
    for id in tx.links(transfer::MODEL, transfer, "move_ids")? {
        let state = tx.text(MODEL, id, "state")?;
        if states.contains(&state.as_str()) {
            found.push(id);
        }
    }
    Ok(found)
}

/// Changes how much is needed, given in the unit in which the product is counted. The line keeps its own unit as long
/// as that can express the quantity.
pub(crate) fn put_needed(tx: &mut Tx, id: i64, needed: Dec) -> Res<()> {
    let product_unit = tx.link(MODEL, id, "product_unit_id")?;
    let own_unit = tx.link(MODEL, id, "unit_id")?;
    let (Some(product_unit), Some(own_unit)) = (product_unit, own_unit) else {
        return Err(refuse("상품의 단위를 먼저 정하십시오."));
    };
    let (quantity, own) = expressed(tx, needed, product_unit, own_unit)?;
    let vals = vals! { "quantity" => quantity, "unit_id" => own };
    tx.write(MODEL, &[id], vals)
}

/// The quantity in the wanted unit if that is exact, or else in the first one.
pub(crate) fn expressed(tx: &mut Tx, quantity: Dec, unit: i64, wanted: i64) -> Res<(Dec, i64)> {
    if unit != wanted {
        let other = unit::convert(tx, quantity, unit, wanted, Round::HalfUp)?;
        if unit::convert(tx, other, wanted, unit, Round::HalfUp)? == quantity {
            return Ok((other, wanted));
        }
    }
    Ok((quantity, unit))
}

/// Whether the goods lie in our stock before (`source_id`) or after (`target_id`) the move, and are counted there.
pub(crate) fn is_counted(tx: &mut Tx, id: i64, end: &str) -> Res<bool> {
    Ok(tx.flag(MODEL, id, "product_id.is_stocked")?
        && tx.flag(MODEL, id, &format!("{end}.is_counted"))?)
}

fn place(label: &str) -> Field {
    many2one(label, location::MODEL)
        .required()
        .on_delete_restrict()
        .stored()
        .editable()
}

fn places(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.link(MODEL, *id, "transfer_id")?.is_none() {
            continue;
        }
        for end in ["source_id", "target_id"] {
            let place = tx.link(MODEL, *id, &format!("transfer_id.{end}"))?;
            tx.assign(MODEL, *id, end, place)?;
        }
    }
    Ok(())
}

fn company(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.link(MODEL, *id, "transfer_id")?.is_some() {
            let company = tx.link(MODEL, *id, "transfer_id.company_id")?;
            tx.assign(MODEL, *id, "company_id", company)?;
        }
    }
    Ok(())
}

fn usual_unit(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let unit = tx.link(MODEL, *id, "product_id.unit_id")?;
        tx.assign(MODEL, *id, "unit_id", unit)?;
    }
    Ok(())
}

fn usual_cost(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let cost = tx.dec(MODEL, *id, "product_id.cost")?;
        tx.assign(MODEL, *id, "unit_cost", cost)?;
    }
    Ok(())
}

fn needed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let quantity = tx.dec(MODEL, *id, "quantity")?;
        let from = tx.link(MODEL, *id, "unit_id")?;
        let to = tx.link(MODEL, *id, "product_id.unit_id")?;
        let needed = match (from, to) {
            (Some(from), Some(to)) if from != to => {
                unit::convert(tx, quantity, from, to, Round::HalfUp)?
            }
            _ => quantity,
        };
        tx.assign(MODEL, *id, "needed", needed)?;
    }
    Ok(())
}

fn sum_reserved(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    sum_lines(tx, ids, "reserved")
}

/// Whether some line is written in another unit than the one in which its product is counted.
fn is_converted(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut found = false;
        for line in tx.links(transfer::MODEL, *id, "move_ids")? {
            let own = tx.link(MODEL, line, "unit_id")?;
            found |= own != tx.link(MODEL, line, "product_unit_id")?;
        }
        tx.assign(transfer::MODEL, *id, "is_converted", found)?;
    }
    Ok(())
}

fn sum_done(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    sum_lines(tx, ids, "done")
}

fn sum_lines(tx: &mut Tx, ids: &[i64], name: &str) -> Res<()> {
    for id in ids {
        let lines = tx.links(MODEL, *id, "line_ids")?;
        let sum = tx.sum(line::MODEL, &lines, name)?;
        tx.assign(MODEL, *id, name, sum)?;
    }
    Ok(())
}

fn available(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let product = tx.link(MODEL, *id, "product_id")?;
        let source = tx.link(MODEL, *id, "source_id")?;
        let (Some(product), Some(source)) = (product, source) else {
            continue;
        };
        let mut sum = Dec::ZERO;
        for row in quant::rows_under(tx, product, source)? {
            sum = sum.add(row.free()?)?;
        }
        tx.assign(MODEL, *id, "available", sum)?;
    }
    Ok(())
}

/// The first product and how many more there are, for lists and cards.
fn summary(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let moves = tx.links(transfer::MODEL, *id, "move_ids")?;
        let Some((first, others)) = moves.split_first() else {
            continue;
        };
        let name = tx.text(MODEL, *first, "product_id.full_name")?;
        let text = if others.is_empty() {
            name
        } else {
            format!("{name} 외 {}건", others.len())
        };
        tx.assign(transfer::MODEL, *id, "summary", text)?;
    }
    Ok(())
}

/// For a list that has one line for all that matters.
fn brief(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let partner = tx.text(transfer::MODEL, *id, "partner_id.label")?;
        let summary = tx.text(transfer::MODEL, *id, "summary")?;
        let parts = [partner, summary];
        let parts: Vec<String> = parts.into_iter().filter(|part| !part.is_empty()).collect();
        tx.assign(transfer::MODEL, *id, "brief", parts.join(" · "))?;
    }
    Ok(())
}

fn check_quantity(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let needed = tx.dec(MODEL, *id, "needed")?;
        if !needed.is_positive() {
            return Err(refuse("'수량'은 재고 단위로 0보다 커야 합니다."));
        }
        check_size(tx, *id, "needed", "수량")?;
        if let Some(product) = tx.link(MODEL, *id, "product_id")?
            && lot::tracking(tx, product)? == lot::Tracking::Serial
            && needed.round_digits(0)? != needed
        {
            return Err(refuse(
                "일련번호로 관리하는 상품의 '수량'은 정수여야 합니다.",
            ));
        }
    }
    Ok(())
}

fn check_goods(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(MODEL, *id, "product_id.type")? != "goods" {
            let name = tx.text(MODEL, *id, "product_id.full_name")?;
            return Err(refuse(&format!(
                "'{name}'은(는) 서비스라서 입출고하지 않습니다."
            )));
        }
    }
    Ok(())
}

fn check_cost(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.dec(MODEL, *id, "unit_cost")?.is_negative() {
            return Err(refuse("'원가'는 0보다 작을 수 없습니다."));
        }
        check_size(tx, *id, "unit_cost", "원가")?;
    }
    Ok(())
}

/// A return has the figures of what goes back, which can be older than the limit.
fn check_size(tx: &mut Tx, id: i64, name: &str, label: &str) -> Res<()> {
    if tx.link(MODEL, id, "return_of_id")?.is_some() {
        return Ok(());
    }
    limit::check(tx, MODEL, id, &[(name, label)])
}

/// A line that is added to a confirmed transfer is confirmed with it.
fn join(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let mut added = Vec::new();
    for id in ids {
        let Some(transfer) = tx.link(MODEL, *id, "transfer_id")? else {
            continue;
        };
        if tx.text(MODEL, *id, "state")? != "draft" {
            continue;
        }
        let state = tx.text(transfer::MODEL, transfer, "state")?;
        if state::is_open(&state) {
            added.push(*id);
        } else if state != "draft" {
            return Err(refuse("끝난 입출고에는 품목을 더할 수 없습니다."));
        }
    }
    crate::work(tx, |tx| steps::confirm_moves(tx, &added))
}

fn keep_product(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(MODEL, *id, "state")? != "draft" && !tx.is_new(MODEL, *id)? {
            return Err(refuse("확정한 품목의 상품은 바꿀 수 없습니다."));
        }
    }
    Ok(())
}

fn follow_needed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let mut open = Vec::new();
    for id in ids {
        if state::is_open(&tx.text(MODEL, *id, "state")?) {
            open.push(*id);
        }
    }
    crate::work(tx, |tx| reserve::settle_for(tx, &open))
}

fn keep_confirmed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let state = tx.text(MODEL, *id, "state")?;
        if state != "draft" {
            return Err(refuse(
                "확정한 품목은 지울 수 없습니다. 수량 입력에서 0으로 적으십시오.",
            ));
        }
    }
    Ok(())
}
