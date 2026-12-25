//! Which days a document can have.

use crate::hands::*;
use crate::setup::*;
use app_account::entry::{self, Kind, LINE, MODEL};
use app_account::{USER, invoice, settings};
use mbase::{Date, DateTime, Json, Res};
use mkernel::*;
use mui::testing::{Browser, open, user};

const DOCUMENTS: [Kind; 4] = [
    Kind::SaleInvoice,
    Kind::PurchaseBill,
    Kind::SaleRefund,
    Kind::PurchaseRefund,
];

fn desk() -> Vec<Vals> {
    vec![item("책상", "2", "1000")]
}

#[test]
fn a_refund_is_never_older_than_its_invoice() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        for kind in [Kind::SaleInvoice, Kind::PurchaseBill] {
            let id = draft(tx, kind, partner, "2026-11-10", desk())?;
            // Written on the tenth, in the books since the twelfth.
            tx.set(MODEL, id, "date", day("2026-11-12"))?;
            entry::post(tx, &[id])?;
            let name = tx.text(MODEL, id, "name")?;
            let mut on = |date: &str, mode: &str| {
                let args = vals! { "date" => day(date), "mode" => mode };
                tx.attempt(|tx| tx.run_action(MODEL, "reverse", &[id], &args))
            };
            for early in ["2026-11-09", "2026-11-11"] {
                let words = refusal(on(early, "now"));
                assert!(words.contains(&name), "{words}");
                assert!(words.contains("2026년 11월 12일"), "{words}");
            }
            on("2026-11-09", "draft")?;
            let refund = tx.links(MODEL, id, "reversal_ids")?[0];
            let words = refusal(tx.attempt(|tx| entry::post(tx, &[refund])));
            assert!(words.contains(&name), "{words}");
            tx.set(MODEL, refund, "invoice_date", day("2026-11-12"))?;
            entry::post(tx, &[refund])?;
            assert_eq!(standing(tx, id)?.3, "reversed");
        }
        Ok(())
    })
}

/// A refund for an order names no invoice, but its items do.
#[test]
fn the_items_of_a_refund_know_their_invoice_too() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let id = draft(tx, Kind::SaleInvoice, partner, "2026-11-10", desk())?;
        entry::post(tx, &[id])?;
        let own = tx.links(MODEL, id, "item_ids")?[0];
        let items = vec![item("책상", "1", "1000").set("refund_of", own)];
        let refund = draft(tx, Kind::SaleRefund, partner, "2026-11-09", items)?;
        let words = refusal(tx.attempt(|tx| entry::post(tx, &[refund])));
        assert!(words.contains("SI/2026/00001"), "{words}");
        tx.set(MODEL, refund, "invoice_date", day("2026-11-10"))?;
        entry::post(tx, &[refund])
    })
}

#[test]
fn the_dialog_proposes_a_day_that_a_refund_can_have() -> Res<()> {
    let app = open(MODULES)?;
    let clerk = user(&app, "clerk", &[USER])?;
    let id = app.run(&Ctx::system(), |tx| {
        let partner = partner(tx, "가온상사")?;
        let id = draft(tx, Kind::SaleInvoice, partner, "2026-12-24", desk())?;
        entry::post(tx, &[id])?;
        Ok(id)
    })?;
    let mut browser = Browser::of(&app, clerk)?;
    let mut proposed = || -> Res<String> {
        browser.visit(&format!("form/{MODEL}/{id}"))?;
        press(&mut browser, "run_reverse")?;
        let date = browser.data("dialog", "/answers/date");
        Ok(date.as_str().unwrap_or("").to_string())
    };
    assert_eq!(proposed()?, "2026-12-24");
    // Today is closed already.
    app.run(&Ctx::system(), |tx| {
        let company = tx.company().unwrap();
        let settings = settings::of(tx, company)?;
        tx.set(settings::MODEL, settings, "lock_date", day("2026-12-26"))
    })?;
    assert_eq!(proposed()?, "2026-12-27");
    Ok(())
}

#[test]
fn documents_wait_for_their_day() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        for kind in DOCUMENTS {
            let id = draft(tx, kind, partner, "2026-12-25", desk())?;
            let words = refusal(tx.attempt(|tx| entry::post(tx, &[id])));
            assert!(words.starts_with("'작성일'"), "{words}");
            assert!(words.contains("2026년 12월 25일"), "{words}");
            // Nor can they be in the books before anything has happened.
            tx.set(MODEL, id, "invoice_date", day("2026-12-24"))?;
            tx.set(MODEL, id, "date", day("2026-12-31"))?;
            let words = refusal(tx.attempt(|tx| entry::post(tx, &[id])));
            assert!(words.starts_with("'전표일'"), "{words}");
            assert!(words.contains("2026년 12월 31일"), "{words}");
            tx.set(MODEL, id, "date", day("2026-12-24"))?;
            entry::post(tx, &[id])?;
        }
        Ok(())
    })
}

/// Rent of next month, and what other parts of the program write by themselves.
#[test]
fn general_entries_may_be_ahead_of_their_day() -> Res<()> {
    run(|tx| {
        let rows = || -> Vec<Vals> {
            vec![
                vals! { "debit" => dec("700"), "name" => "임차료" },
                vals! { "credit" => dec("700"), "name" => "임차료" },
            ]
        };
        let (rent, cash) = (account(tx, "6040")?, account(tx, "1010")?);
        for is_automatic in [false, true] {
            let vals = vals! { "date" => day("2027-01-31"), "is_automatic" => is_automatic };
            let mut lines = Vec::new();
            for (row, account) in rows().into_iter().zip([rent, cash]) {
                lines.push(row.set("account_id", account));
            }
            let id = entry::create_posted(tx, vals, lines)?;
            assert_eq!(tx.text(MODEL, id, "state")?, "posted");
        }
        Ok(())
    })
}

#[test]
fn nothing_is_due_before_it_is_written() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        for kind in DOCUMENTS {
            let id = draft(tx, kind, partner, "2026-11-10", desk())?;
            let result = tx.attempt(|tx| tx.set(MODEL, id, "due", day("2026-11-09")));
            let words = refusal(result);
            assert!(words.starts_with("'기한'"), "{words}");
            assert!(words.contains("2026년 11월 10일"), "{words}");
            tx.set(MODEL, id, "due", day("2026-11-10"))?;
            // A later day of the document takes the day of the payment along.
            tx.set(MODEL, id, "invoice_date", day("2026-11-20"))?;
            assert_eq!(tx.date(MODEL, id, "due")?, Some(day("2026-11-20")));
            let vals = vals! {
                "partner_id" => partner, "invoice_date" => day("2026-11-10"),
                "due" => day("2026-11-01"),
            };
            let words = refusal(tx.attempt(|tx| invoice::create(tx, kind, vals, desk())));
            assert!(words.starts_with("'기한'"), "{words}");
        }
        // A general entry has no such day.
        let entry = tx.create(MODEL, vals! { "due" => day("2026-01-01") })?;
        tx.set(MODEL, entry, "due", day("2025-01-01"))
    })
}

/// Without a day of its own an invoice gets that of the posting, which can't be in the past.
#[test]
fn an_invoice_without_a_day_keeps_the_day_that_somebody_gave_for_paying() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let make = |tx: &mut Tx, due: &str| {
            let vals = vals! { "partner_id" => partner, "due" => day(due) };
            tx.attempt(|tx| invoice::create(tx, Kind::SaleInvoice, vals, desk()))
        };
        let words = refusal(make(tx, "2026-12-23"));
        assert!(words.starts_with("'기한'"), "{words}");
        assert!(words.contains("작성일"), "{words}");
        let id = make(tx, "2027-01-31")?;
        let words = refusal(tx.attempt(|tx| tx.set(MODEL, id, "due", day("2026-12-23"))));
        assert!(words.starts_with("'기한'"), "{words}");
        entry::post(tx, &[id])?;
        assert_eq!(tx.date(MODEL, id, "invoice_date")?, Some(tx.today()));
        assert_eq!(tx.date(MODEL, id, "due")?, Some(day("2027-01-31")));
        let owed = receivable(tx, id)?;
        assert_eq!(tx.date(LINE, owed, "due")?, Some(day("2027-01-31")));
        Ok(())
    })
}

#[test]
fn the_form_shows_the_reason_at_the_date() -> Res<()> {
    let app = open(MODULES)?;
    let clerk = user(&app, "clerk", &[USER])?;
    let id = app.run(&Ctx::system(), |tx| {
        let partner = partner(tx, "가온상사")?;
        draft(tx, Kind::SaleInvoice, partner, "2026-11-10", desk())
    })?;
    let mut browser = Browser::of(&app, clerk)?;
    browser.visit(&format!("form/{MODEL}/{id}"))?;
    press(&mut browser, "edit")?;
    fill(&mut browser, "due", Json::from("2026-11-01"))?;
    press(&mut browser, "save")?;
    let due = app.run(&Ctx::system(), |tx| tx.date(MODEL, id, "due"))?;
    assert_eq!(due, Some(day("2026-11-10")));
    let shown = browser.data("main", "").to_string();
    assert!(shown.contains("작성일(2026년 11월 10일)"), "{shown}");
    Ok(())
}

/// Documents could be ahead of their day before this rule. They can be taken back on the day that the dialog proposes.
#[test]
fn an_old_invoice_of_a_day_to_come_can_be_refunded() -> Res<()> {
    let mut db = books()?;
    let today = DateTime::from_secs(1_798_070_400)?;
    db.clock().set(today.add_secs(14 * 24 * 60 * 60)?);
    let id = db.run(&Ctx::system(), |tx| {
        let partner = partner(tx, "가온상사")?;
        let id = draft(tx, Kind::SaleInvoice, partner, "2027-01-05", desk())?;
        entry::post(tx, &[id])?;
        Ok(id)
    })?;
    db.clock().set(today);
    db.run(&Ctx::system(), |tx| {
        let on = |date: &str| vals! { "date" => day(date) };
        for wrong in ["2026-12-24", "2027-01-06"] {
            let result = tx.attempt(|tx| tx.run_action(MODEL, "reverse", &[id], &on(wrong)));
            let words = refusal(result);
            assert!(words.contains("2027년 1월"), "{words}");
        }
        tx.run_action(MODEL, "reverse", &[id], &on("2027-01-05"))?;
        assert_eq!(standing(tx, id)?.3, "reversed");
        Ok(())
    })?;
    db.audit()
}

/// Before that day the books would have money going back that had not come yet.
#[test]
fn a_payment_is_taken_back_between_its_day_and_today() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let id = draft(tx, Kind::SaleInvoice, partner, "2026-11-10", desk())?;
        entry::post(tx, &[id])?;
        let paid = vals! { "date" => day("2026-11-12") };
        tx.run_action(MODEL, "pay", &[id], &paid)?;
        let money = tx
            .find(MODEL, field("payment_id").is_set())?
            .expect("the entry of the payment");
        let mut on = |date: Date| {
            let args = vals! { "date" => date };
            tx.attempt(|tx| tx.run_action(MODEL, "reverse", &[money], &args))
        };
        let words = refusal(on(day("2026-11-11")));
        assert!(words.contains("2026년 11월 12일"), "{words}");
        let words = refusal(on(day("2027-11-12")));
        assert!(words.contains("2027년 11월 12일"), "{words}");
        on(day("2026-11-12"))?;
        assert_eq!(standing(tx, id)?.3, "not_paid");
        Ok(())
    })
}
