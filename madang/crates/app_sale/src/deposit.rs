//! Down payments: a part of an order that is invoiced before the goods go. The last invoice takes it off again, to the
//! won.

mod screens;

pub(crate) use screens::screens;

use crate::{billing, order};
use app_account::{READER, entry, tax};
use app_crm::OWN;
use mbase::{Dec, Res};
use mkernel::*;

pub const MODEL: &str = "sale.deposit";

const STATES: [(&str, &str); 3] = [("open", "남아 있음"), ("used", "모두 뺌"), ("void", "취소")];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let amount = |label: &str| money(label, "currency_id");
    b.model(MODEL, "선급금")
        .field(
            "order_id",
            many2one("주문", order::MODEL)
                .required()
                .readonly()
                .on_delete_cascade(),
        )
        .field("name", text("내용").required().readonly())
        .field("date", date("청구한 날").readonly().default(today()))
        .field(
            "currency_id",
            related("통화", "order_id.currency_id").stored(),
        )
        .field(
            "tax_ids",
            many2many("세금", tax::MODEL)
                .readonly()
                .help("한 선급금에는 세금이 같은 품목의 몫만 들어 있습니다."),
        )
        .field(
            "total",
            amount("금액").readonly().help("세금을 더한 금액입니다."),
        )
        .field(
            "item_ids",
            one2many("송장 품목", entry::LINE, "sale_deposit_id"),
        )
        .field(
            "charged",
            amount("청구함")
                .stored()
                .help("취소하지 않은 송장으로 청구한 금액에서 환불을 뺀 것입니다."),
        )
        .field("deducted", amount("송장에서 뺌").stored())
        .field("open", amount("남음").stored())
        .field("state", choice("상태", &STATES).stored())
        .compute(
            &["charged", "deducted", "open", "state"],
            standing,
            &[
                "item_ids.sale_deposit_amount",
                "item_ids.is_deduction",
                "item_ids.state",
                "item_ids.move_kind",
            ],
        )
        .order("order_id, id")
        .permit(OWN, "r", field("order_id").allows(Access::Read))
        .permit(READER, "r", field("order_id").allows(Access::Read))
        .done()
}

fn standing(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let (mut charged, mut deducted) = (Dec::ZERO, Dec::ZERO);
        for item in tx.links(MODEL, *id, "item_ids")? {
            let signed = billing::signed(tx, item, "sale_deposit_amount")?;
            if tx.flag(entry::LINE, item, "is_deduction")? {
                deducted = deducted.sub(signed)?;
            } else {
                charged = charged.add(signed)?;
            }
        }
        let open = charged.sub(deducted)?;
        let state = match (open.is_zero(), charged.is_zero()) {
            (false, _) => "open",
            (true, false) => "used",
            (true, true) => "void",
        };
        tx.assign(MODEL, *id, "charged", charged)?;
        tx.assign(MODEL, *id, "deducted", deducted)?;
        tx.assign(MODEL, *id, "open", open)?;
        tx.assign(MODEL, *id, "state", state)?;
    }
    Ok(())
}
