//! The buttons of an order.

use super::{CANCELLED, CONFIRMED, DRAFT, MODEL, QUOTATION, dialogs, state};
use crate::billing::{self, Bill, Deposits};
use crate::{credit, delivery, line, one, refuse};
use app_account::entry;
use app_base::currency;
use app_crm::{MANAGER, lead};
use mbase::{Dec, Error, Res};
use mcalc::money;
use mkernel::*;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    let is_quotation = || field("state").is_in(QUOTATION);
    let is_order = || field("state").eq(CONFIRMED);
    let is_open = || is_order().and(field("is_closed").eq(false));
    let has_due = || field("invoice_state").is_in(["due", "refund"]);
    let has_services = field("line_ids").any(
        field("kind")
            .eq(line::ITEM)
            .and(field("is_goods").eq(false))
            .and(field("invoice_rule").eq("delivered")),
    );
    b.extend(MODEL)
        .action(Action::new("send", "보냄으로 표시", send).visible_when(field("state").eq(DRAFT)))
        .action(Action::new("confirm", "주문 확정", confirm).visible_when(is_quotation()))
        .action(
            Action::new("reprice", "가격 다시 계산", reprice)
                .visible_when(is_quotation())
                .ask("직접 고친 단가와 할인도 가격표의 값으로 바꿀까요?"),
        )
        .action(
            Action::new("invoice", "송장 만들기", invoice).visible_when(is_open().and(has_due())),
        )
        .action(
            Action::new("invoice_some", "일부만 청구", invoice_some)
                .visible_when(is_open().and(field("invoice_state").eq("due"))),
        )
        .action(Action::new("deposit", "선급금 청구", deposit).visible_when(
            is_open().and(field("invoice_state").is_in(["waiting", "due", "claims"])),
        ))
        .action(
            Action::new("replan", "출고 다시 계획", replan)
                .visible_when(is_order().and(field("has_missing").eq(true))),
        )
        .action(
            Action::new("serve", "마친 수량 적기", serve)
                .visible_when(is_order().and(has_services)),
        )
        .action(
            Action::new("lock", "잠그기", lock)
                .visible_when(is_order().and(field("is_locked").eq(false))),
        )
        .action(
            Action::new("unlock", "잠금 풀기", unlock)
                .visible_when(is_order().and(field("is_locked").eq(true)))
                .groups(&[MANAGER]),
        )
        .action(
            Action::new("finish", "청구 마감", finish)
                .visible_when(is_open().and(field("invoice_state").ne("done")))
                .ask("더 청구하지 않고 마감할까요? 나중에 다시 열 수 있습니다."),
        )
        .action(
            Action::new("reopen", "청구 다시 열기", reopen)
                .visible_when(is_order().and(field("is_closed").eq(true))),
        )
        .action(
            Action::new("cancel", "취소", cancel)
                .visible_when(field("state").ne(CANCELLED))
                .ask("취소할까요? 준비하던 출고와 초안 송장도 취소됩니다."),
        )
        .action(Action::new("reset", "다시 작성", reset).visible_when(field("state").eq(CANCELLED)))
        .done()
}

fn send(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        state::send(tx, *id)?;
    }
    Ok(Outcome::Notice("보낸 견적으로 표시했습니다.".to_string()))
}

/// Asks first if the quotation has expired or the customer would owe too much, and whether its chance is won with it.
fn confirm(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let id = one(ids)?;
    state::check(tx, id)?;
    let chance = open_chance(tx, id)?;
    let until = tx.date(MODEL, id, "valid_until")?;
    let is_late = until.is_some_and(|until| until < tx.today());
    if !args.flag("asked")
        && let Some(name) =
            dialogs::confirming(credit::would_exceed(tx, id)?, is_late, chance.is_some())
    {
        return Ok(Outcome::Dialog {
            name,
            args: vals! { "asked" => true, "win" => true },
        });
    }
    state::confirm(tx, id)?;
    if let Some(chance) = chance
        && args.flag("win")
    {
        let worth = tx.dec(MODEL, id, "book_untaxed")?;
        tx.set(lead::MODEL, chance, "expected_revenue", worth)?;
        lead::win(tx, &[chance])?;
    }
    Ok(Outcome::Notice("주문을 확정했습니다.".to_string()))
}

/// The chance behind a quotation, if it is open and the user may close it.
fn open_chance(tx: &mut Tx, id: i64) -> Res<Option<i64>> {
    let Some(chance) = tx.sudo(|tx| tx.link(MODEL, id, "lead_id"))? else {
        return Ok(None);
    };
    let is_mine = tx.may_record(lead::MODEL, chance, Access::Update)?;
    if is_mine
        && tx.text(lead::MODEL, chance, "state")? == "open"
        && tx.link(lead::MODEL, chance, "partner_id")?.is_some()
    {
        return Ok(Some(chance));
    }
    Ok(None)
}

fn reprice(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        for own in super::items(tx, *id)? {
            line::release_price(tx, own)?;
        }
    }
    Ok(Outcome::Notice(
        "가격표의 값으로 다시 계산했습니다.".to_string(),
    ))
}

/// One invoice for each customer, or for each order of theirs that has other terms.
fn invoice(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let mut bills = Vec::new();
    let mut has_amounts = false;
    for id in ids {
        let mut bill = billing::due(tx, *id)?;
        let mut wants = Vec::new();
        for (own, open) in bill.wants {
            // How much of the money is due now, only people know.
            if open.is_positive() && line::is_by_amount(tx, own)? {
                has_amounts = true;
            } else {
                wants.push((own, open));
            }
        }
        bill.wants = wants;
        bills.push(bill);
    }
    if has_amounts {
        if let [_] = ids {
            return Ok(Outcome::Dialog {
                name: dialogs::SOME.to_string(),
                args: Vals::new(),
            });
        }
        return Err(refuse(
            "금액으로 청구하는 품목이 있는 주문은 하나씩 열어 이번에 청구할 금액을 적으십시오.",
        ));
    }
    let made = billing::create(tx, &bills)?;
    shown(tx, &made)
}

/// `lines` holds the quantities and amounts, `takes_deposits` the wish to take the down payment off already.
fn invoice_some(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let id = one(ids)?;
    if !args.has("lines") {
        return Ok(Outcome::Dialog {
            name: dialogs::SOME.to_string(),
            args: Vals::new(),
        });
    }
    let mut wants = Vec::new();
    for row in args.rows("lines") {
        let own = row.int("id")?;
        let (right, wrong) = if line::is_by_amount(tx, own)? {
            ("amount", "quantity")
        } else {
            ("quantity", "amount")
        };
        let has = |name: &str| -> Res<bool> {
            Ok(!row.value(name).is_empty() && !row.dec(name)?.is_zero())
        };
        if has(wrong)? {
            return Err(refuse(
                "금액으로 청구하는 품목에는 '이번 금액'만, 다른 품목에는 '이번에 청구'만 적으십시오.",
            ));
        }
        if has(right)? {
            wants.push((own, row.dec(right)?));
        }
    }
    if wants.is_empty() {
        return Err(refuse("청구할 수량이나 금액을 적으십시오."));
    }
    let bill = Bill {
        order: id,
        wants,
        deposits: if args.flag("takes_deposits") {
            Deposits::AtOnce
        } else {
            Deposits::AtLast
        },
        is_claim: false,
    };
    let made = billing::create(tx, &[bill])?;
    shown(tx, &made)
}

fn shown(tx: &mut Tx, made: &[i64]) -> Res<Outcome> {
    if let [only] = made
        && tx.may_record(entry::MODEL, *only, Access::Read)?
    {
        return Ok(Outcome::open(entry::MODEL, *only));
    }
    Ok(Outcome::Notice(format!(
        "송장 초안 {}건을 만들었습니다.",
        made.len()
    )))
}

/// `percent` of the whole order, or `amount`. One of them is asked for.
fn deposit(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let id = one(ids)?;
    if !args.has("percent") && !args.has("amount") {
        return Ok(Outcome::Dialog {
            name: dialogs::DEPOSIT.to_string(),
            args: Vals::new(),
        });
    }
    let has = |name: &str| !args.value(name).is_empty();
    let (amount, name) = match (has("percent"), has("amount")) {
        (true, false) => {
            let percent = args.dec("percent")?;
            let is_part = percent.is_positive() && percent <= Dec::from(100);
            if !is_part {
                return Err(refuse("'비율(%)'은 0보다 크고 100 이하입니다."));
            }
            let currency = crate::must(tx.link(MODEL, id, "currency_id")?, "통화")?;
            let step = currency::step(tx, currency)?;
            let total = tx.dec(MODEL, id, "total")?;
            let amount = money::percent_of(total, percent, step)?;
            (amount, format!("선급금 {}%", percent.shown()))
        }
        (false, true) => (args.dec("amount")?, "선급금".to_string()),
        _ => {
            return Err(refuse("'비율(%)'과 금액 가운데 하나만 적으십시오."));
        }
    };
    let made = billing::charge(tx, id, amount, &name)?;
    shown(tx, &[made])
}

fn replan(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    crate::work(tx, |tx| {
        for id in ids {
            delivery::cover_all(tx, *id)?;
        }
        Ok(())
    })?;
    Ok(Outcome::Notice(
        "빠진 출고를 다시 계획했습니다.".to_string(),
    ))
}

fn serve(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let id = one(ids)?;
    if !args.has("lines") {
        return Ok(Outcome::Dialog {
            name: dialogs::SERVE.to_string(),
            args: Vals::new(),
        });
    }
    for row in args.rows("lines") {
        let own = row.int("id")?;
        if tx.link(line::MODEL, own, "order_id")? != Some(id)
            || tx.flag(line::MODEL, own, "is_goods")?
        {
            return Err(Error::Invalid("이 주문의 서비스가 아닙니다.".to_string()));
        }
        tx.set(line::MODEL, own, "served", row.dec("quantity")?)?;
    }
    Ok(Outcome::Done)
}

fn lock(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        state::lock(tx, *id)?;
    }
    Ok(Outcome::Done)
}

fn unlock(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        state::unlock(tx, *id)?;
    }
    Ok(Outcome::Done)
}

fn finish(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.write(MODEL, ids, vals! { "is_closed" => true })?;
    Ok(Outcome::Done)
}

fn reopen(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.write(MODEL, ids, vals! { "is_closed" => false })?;
    Ok(Outcome::Done)
}

fn cancel(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        state::cancel(tx, *id)?;
    }
    Ok(Outcome::Done)
}

fn reset(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        state::reset(tx, *id)?;
    }
    Ok(Outcome::Done)
}
