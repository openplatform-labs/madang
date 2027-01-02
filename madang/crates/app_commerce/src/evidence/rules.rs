//! When evidence is made. Each document has a print of all that its evidence would say, which the kernel keeps up to date,
//! so nothing that changes a document can go by without a new edition. Who may see it is decided here as well.

use super::content::{self, CONFIRMED, GONE, OF_INVOICE, OF_ORDER, POSTED, STATE, print};
use super::{Kind, MODEL, latest, note, note_gone, sign};
use app_account::entry;
use app_crm::{MANAGER, OWN};
use app_sale::order;
use app_stock::transfer;
use mbase::{Json, Res};
use mkernel::*;

const PRINT: &str = "evidence_print";
/// What we send a customer. What we get from a vendor is for them to prove.
pub(super) const INVOICES: [&str; 2] = ["sale_invoice", "sale_refund"];

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.extend(order::MODEL)
        .field(PRINT, hidden().compute(print_order, OF_ORDER).stored())
        .field("evidence_ids", one2many("거래 증거", MODEL, "order_id"))
        .on_create(order_made)
        .on_change(&[PRINT], order_changed)
        .on_delete(order_gone)
        .done()?;
    b.extend(entry::MODEL)
        .field(PRINT, hidden().compute(print_invoice, OF_INVOICE).stored())
        .field("evidence_ids", one2many("거래 증거", MODEL, "entry_id"))
        .on_create(invoice_made)
        .on_change(&[PRINT], invoice_changed)
        .on_delete(invoice_gone)
        .done()?;
    b.extend(transfer::MODEL)
        .on_change(
            &["name", "partner_id", "done_date", "state"],
            delivery_changed,
        )
        .done()?;
    let seen = || {
        field("order_id")
            .allows(Access::Read)
            .or(field("entry_id").allows(Access::Read))
    };
    b.extend(MODEL)
        .field(
            "signature_ids",
            one2many("서명", sign::MODEL, "evidence_id"),
        )
        .field(
            "agreement",
            choice("고객의 확인", &sign::AGREEMENTS).compute(
                sign::agreement,
                &[
                    "kind",
                    "is_again",
                    "signature_ids.owner",
                    "signature_ids.way",
                    "signature_ids.state",
                ],
            ),
        )
        .permit(MANAGER, "r", Domain::All)
        .permit(OWN, "r", seen())
        .restrict("r", in_my_companies())
        .done()
}

fn hidden() -> Field {
    text("증거에 적을 내용의 해시")
        .groups(&[])
        .readonly()
        .no_copy()
}

fn print_order(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let print = print(tx, Kind::Order, *id)?;
        tx.assign(order::MODEL, *id, PRINT, print)?;
    }
    Ok(())
}

/// Nothing for what isn't an invoice of ours.
fn print_invoice(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let print = if is_ours(tx, *id)? {
            print(tx, Kind::Invoice, *id)?
        } else {
            String::new()
        };
        tx.assign(entry::MODEL, *id, PRINT, print)?;
    }
    Ok(())
}

fn is_ours(tx: &mut Tx, id: i64) -> Res<bool> {
    let kind = tx.text(entry::MODEL, id, "kind")?;
    Ok(INVOICES.contains(&kind.as_str()))
}

/// What has never counted needs no evidence, and what has some keeps it up to date.
fn follow(tx: &mut Tx, kind: Kind, id: i64, counts: &str) -> Res<()> {
    if tx.text(kind.model(), id, STATE)? == counts || latest(tx, kind, id)?.is_some() {
        note(tx, kind, id, "")?;
    }
    Ok(())
}

/// What comes in the same transaction as its record is no change, until its print has been asked for.
fn first_print(tx: &mut Tx, model: &str, ids: &[i64]) -> Res<()> {
    for id in ids {
        tx.text(model, *id, PRINT)?;
    }
    Ok(())
}

fn order_made(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    first_print(tx, order::MODEL, ids)?;
    order_changed(tx, ids)
}

fn order_changed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        follow(tx, Kind::Order, *id, CONFIRMED)?;
    }
    Ok(())
}

fn order_gone(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        note_gone(tx, Kind::Order, *id)?;
    }
    Ok(())
}

fn invoice_made(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    first_print(tx, entry::MODEL, ids)?;
    invoice_changed(tx, ids)
}

fn invoice_changed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if is_ours(tx, *id)? {
            follow(tx, Kind::Invoice, *id, POSTED)?;
        }
    }
    Ok(())
}

fn invoice_gone(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        note_gone(tx, Kind::Invoice, *id)?;
    }
    Ok(())
}

/// Nobody has to say that they got the goods, so only what was said is kept up to date.
fn delivery_changed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if latest(tx, Kind::Delivery, *id)?.is_some() {
            note(tx, Kind::Delivery, *id, "")?;
        }
    }
    Ok(())
}

/// What we call the fields, for the reason of a new edition.
const LABELS: [(&str, &str); 23] = [
    ("number", "번호"),
    ("confirmed", "주문일"),
    ("kind", "종류"),
    ("date", "날짜"),
    ("invoice_date", "청구일"),
    ("due", "기한"),
    ("customer", "고객"),
    ("deliver_to", "받는 곳"),
    ("reference", "고객의 번호"),
    ("channel", "판매 채널"),
    ("price_list", "가격표"),
    ("terms", "결제 조건"),
    ("currency", "통화"),
    ("note", "할 말"),
    ("lines", "품목"),
    ("untaxed", "공급가액"),
    ("tax", "세액"),
    ("total", "합계"),
    ("order", "주문"),
    ("member", "사람"),
    ("algorithm", "방식"),
    ("public", "공개 열쇠"),
    (STATE, "상태"),
];

/// The names of what differs, but for names that are only told along.
pub(super) fn differing(before: &Json, after: &Json) -> Vec<&'static str> {
    let (before, after) = (content::bare(before), content::bare(after));
    LABELS
        .iter()
        .filter(|(name, _)| before.get(name) != after.get(name))
        .map(|(_, label)| *label)
        .collect()
}

pub(super) fn difference(before: &Json, after: &Json) -> String {
    let state = |it: &Json| {
        it.get(STATE)
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let (was, is) = (state(before), state(after));
    if was == is {
        return format!("바뀐 것: {}", differing(before, after).join(", "));
    }
    match is.as_str() {
        "cancelled" => "취소",
        "draft" | "sent" => "초안으로 되돌림",
        CONFIRMED | POSTED => "다시 확정",
        "ended" => "쓰지 않기로 함",
        GONE => "지움",
        _ => "상태가 바뀜",
    }
    .to_string()
}
