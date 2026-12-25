//! No entry is so large that the reports can't add it up any more, and what is there already can be taken back.

use crate::setup::*;
use app_account::entry::{self, Kind, LINE, MODEL as MOVE};
use app_account::{invoice, payment};
use mbase::Res;
use mkernel::*;

const MOST: &str = "999999999999";
const HUGE: &str = "800000000000000";
const TRILLION: &str = "1000000000000";

/// An item without taxes.
fn free(quantity: &str, price: &str) -> Vals {
    item("물건", quantity, price).set("tax_ids", vec![Cmd::Set(Vec::new())])
}

fn too_large<T: std::fmt::Debug>(result: Res<T>) {
    let words = refusal(result);
    assert!(words.contains("너무 큽니다"), "{words}");
}

#[test]
fn an_invoice_stays_below_a_trillion_as_a_draft_too() -> Res<()> {
    run(|tx| {
        let customer = partner(tx, "가온상사")?;
        for kind in [Kind::SaleInvoice, Kind::PurchaseBill, Kind::SaleRefund] {
            draft(tx, kind, customer, "2026-12-20", vec![free("1", MOST)])?;
            for (quantity, price) in [
                ("1", TRILLION),
                ("1", HUGE),
                ("4", "300000000000"),
                (HUGE, "0"),
            ] {
                let items = vec![free(quantity, price)];
                too_large(tx.attempt(|tx| draft(tx, kind, customer, "2026-12-20", items)));
            }
            let items = vec![free("1", "600000000000"), free("1", "400000000000")];
            too_large(tx.attempt(|tx| draft(tx, kind, customer, "2026-12-20", items)));
        }
        Ok(())
    })
}

/// What it comes to in won is known when it is posted.
#[test]
fn an_invoice_in_dollars_stays_below_a_trillion_won() -> Res<()> {
    run(|tx| {
        let customer = partner(tx, "가온상사")?;
        rate(tx, "USD", "2026-12-01", "1400")?;
        let dollar = currency(tx, "USD")?;
        tx.set("res.currency", dollar, "active", true)?;
        let vals = vals! {
            "partner_id" => customer,
            "currency_id" => dollar,
            "invoice_date" => day("2026-12-20"),
        };
        let made = invoice::create(tx, Kind::SaleInvoice, vals, vec![free("1", "1000000000")])?;
        let words = refusal(tx.attempt(|tx| entry::post(tx, &[made])));
        assert!(words.contains("회사 통화"), "{words}");
        Ok(())
    })
}

#[test]
fn an_entry_stays_below_a_trillion_on_both_sides() -> Res<()> {
    run(|tx| {
        let (bank, capital) = (account(tx, "1020")?, account(tx, "3010")?);
        for (debit, credit) in [(HUGE, HUGE), (HUGE, "0"), ("0", TRILLION)] {
            too_large(tx.attempt(|tx| {
                let lines = vec![
                    vals! { "account_id" => bank, "debit" => dec(debit) },
                    vals! { "account_id" => capital, "credit" => dec(credit) },
                ];
                entry::create(tx, vals! {}, lines)
            }));
        }
        let half = || vals! { "account_id" => capital, "credit" => dec("500000000000") };
        too_large(tx.attempt(|tx| entry::create(tx, vals! {}, vec![half(), half()])));
        Ok(())
    })
}

#[test]
fn a_payment_stays_below_a_trillion() -> Res<()> {
    run(|tx| {
        let customer = partner(tx, "가온상사")?;
        let bank = tx.find("account.journal", field("type").eq("bank"))?;
        let mut pay = |amount: &str| {
            let vals =
                vals! { "partner_id" => customer, "journal_id" => bank, "amount" => dec(amount) };
            tx.attempt(|tx| tx.create(payment::MODEL, vals))
        };
        pay(MOST)?;
        too_large(pay(TRILLION));
        too_large(pay(HUGE));
        Ok(())
    })
}

/// It is from the time before this rule, or it opens the books with all that a company has.
#[test]
fn what_is_too_large_already_can_be_taken_back() -> Res<()> {
    let mut db = books()?;
    let old = db.run(&Ctx::system(), |tx| {
        let (bank, capital) = (account(tx, "1020")?, account(tx, "3010")?);
        let lines = vec![
            vals! { "account_id" => bank, "debit" => dec("2000000000000") },
            vals! { "account_id" => capital, "credit" => dec("2000000000000") },
        ];
        entry::create_posted(tx, vals! { "is_automatic" => true }, lines)
    })?;
    db.run(&Ctx::system(), |tx| {
        tx.set(MOVE, old, "is_automatic", false)
    })?;
    db.run(&Ctx::system(), |tx| {
        tx.run_action(MOVE, "reverse", &[old], &vals! {})?;
        let back = tx.find(MOVE, field("reversed_id").eq(old))?.unwrap();
        assert_eq!(tx.text(MOVE, back, "state")?, "posted");
        Ok(())
    })?;
    db.run(&Ctx::system(), |tx| {
        let all = tx.search(LINE, Domain::All)?;
        assert_eq!(all.len(), 4);
        assert!(tx.sum(LINE, &all, "balance")?.is_zero());
        Ok(())
    })
}

/// As if it had been made before the rule.
fn from_before(db: &mut Db, item: Vals, is_posted: bool) -> Res<i64> {
    let id = db.run(&Ctx::system(), |tx| {
        let customer = partner(tx, "가온상사")?;
        let vals = vals! {
            "partner_id" => customer, "invoice_date" => day("2026-12-01"), "is_automatic" => true,
        };
        let id = invoice::create(tx, Kind::SaleInvoice, vals, vec![item])?;
        if is_posted {
            entry::post(tx, &[id])?;
        }
        Ok(id)
    })?;
    db.run(&Ctx::system(), |tx| tx.set(MOVE, id, "is_automatic", false))?;
    Ok(id)
}

/// An order names no invoice when it asks for a refund, only the items.
#[test]
fn an_old_invoice_can_be_refunded_by_its_items() -> Res<()> {
    for (quantity, price) in [("2", TRILLION), (TRILLION, "0.1")] {
        let mut db = books()?;
        let old = from_before(&mut db, free(quantity, price), true)?;
        db.run(&Ctx::system(), |tx| {
            let own = tx.links(MOVE, old, "item_ids")?[0];
            let customer = tx.link(MOVE, old, "partner_id")?.unwrap();
            let items = vec![free(quantity, price).set("refund_of", own)];
            let back = draft(tx, Kind::SaleRefund, customer, "2026-12-24", items)?;
            entry::post(tx, &[back])
        })?;
        let result = db.run(&Ctx::system(), |tx| {
            let customer = partner(tx, "나래물산")?;
            let items = vec![free(quantity, price)];
            draft(tx, Kind::SaleRefund, customer, "2026-12-24", items)
        });
        too_large(result);
    }
    Ok(())
}

#[test]
fn an_old_draft_can_be_given_up_but_not_taken_up_again() -> Res<()> {
    let mut db = books()?;
    let old = from_before(&mut db, free("2", TRILLION), false)?;
    let act = |tx: &mut Tx, name: &str| tx.run_action(MOVE, name, &[old], &vals! {});
    db.run(&Ctx::system(), |tx| act(tx, "cancel"))?;
    let words = refusal(db.run(&Ctx::system(), |tx| act(tx, "reset")));
    assert!(words.contains("너무 큽니다"), "{words}");
    Ok(())
}
