//! What the user sees of entries: a list each for sales, purchases and all entries, and one form for all kinds.

mod dialogs;
mod form;
mod lists;

use super::{LINE, MODEL};
use mkernel::{Domain, field};
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    let states = [("posted", Tone::Good)];
    s.tones(MODEL, "state", &states);
    s.tones(LINE, "state", &states);
    s.tones(
        MODEL,
        "payment_state",
        &[
            ("not_paid", Tone::Neutral),
            ("partial", Tone::Info),
            ("paid", Tone::Good),
        ],
    );
    lists::sale(s);
    lists::purchase(s);
    lists::all(s);
    lists::lines(s);
    form::entry(s);
    form::line(s);
    dialogs::pay(s);
    dialogs::reverse(s);
    dialogs::release(s);
    s.button(MODEL, "release", Button::new().asks("account.release"));
    s.button(
        MODEL,
        "pay",
        Button::new()
            .asks("account.pay")
            .label_when(brings_money(), "수금")
            .label_when(costs_money(), "지급"),
    );
    let is_payment = field("payment_ids").is_set();
    s.button(
        MODEL,
        "reverse",
        Button::new()
            .asks("account.reverse")
            .label_when(is_payment, "수금·지급 되돌리기")
            .label_when(field("kind").eq("entry"), "역분개")
            .label_when(field("kind").ne("entry"), "환불"),
    );
    s.button(MODEL, "cancel", Button::new().danger());
}

fn brings_money() -> Domain {
    field("kind").is_in(["sale_invoice", "purchase_refund"])
}

fn costs_money() -> Domain {
    field("kind").is_in(["purchase_bill", "sale_refund"])
}
