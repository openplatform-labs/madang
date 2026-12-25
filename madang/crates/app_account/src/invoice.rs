//! Drafts of invoices, bills and refunds for other modules.

use crate::entry::{self, Kind};
use mbase::{Dec, Res};
use mkernel::*;

/// Makes a draft. `vals` are fields of `account.move` and need a `partner_id`; those that follow from others, such as the
/// journal, the currency and the payment term, may be left out. Each of `items` holds fields of `account.move.line`:
/// `product_id`, `name`, `quantity`, `unit_id`, `unit_price`, `discount`, `tax_ids`, `account_id` and what modules add,
/// such as `sale_line_id`. What is left out comes from the product. An item with `kind` `section` or `note` has only a
/// `name`. The items keep their order unless they have a `sequence`. Runs without the rights of the user.
pub fn create(tx: &mut Tx, kind: Kind, vals: Vals, items: Vec<Vals>) -> Res<i64> {
    let mut commands = Vec::new();
    let mut place = 0i64;
    for item in items {
        place = place.saturating_add(10);
        let item = if item.has("sequence") {
            item
        } else {
            item.set("sequence", place)
        };
        commands.push(Cmd::Create(item));
    }
    let vals = vals.set("kind", kind.code()).set("item_ids", commands);
    tx.sudo(|tx| tx.create(entry::MODEL, vals))
}

/// The items of a posted invoice or bill of which something can still be refunded, each with how much in its own unit.
/// Drafts of refunds take away too. Runs without the rights of the user.
pub fn refundable(tx: &mut Tx, id: i64) -> Res<Vec<(i64, Dec)>> {
    tx.sudo(|tx| entry::refundable(tx, id))
}

/// For a refund that somebody makes without choosing an invoice: shares a quantity above zero, in this unit, among the
/// posted items whose field `by` is `line`. Give each part as an item of its own, with the item that it names as
/// `refund_of`. What was never invoiced has none. Runs without the rights of the user.
pub fn sources(
    tx: &mut Tx,
    by: &str,
    line: i64,
    quantity: Dec,
    unit: Option<i64>,
) -> Res<Vec<(Option<i64>, Dec)>> {
    tx.sudo(|tx| entry::sources(tx, by, line, quantity, unit))
}
