//! What is held back of an invoice until the work is taken over.

use crate::setup::*;
use app_account::entry::{self, Kind, LINE, MODEL};
use mbase::{Dec, Res};
use mkernel::*;

/// Posted over 1,000,000 and its taxes, with 50,000 held back.
fn held(tx: &mut Tx, kind: Kind, partner: i64) -> Res<i64> {
    let made = draft(
        tx,
        kind,
        partner,
        "2026-11-02",
        vec![item("설비", "1", "1000000")],
    )?;
    tx.set(MODEL, made, "held", dec("50000"))?;
    entry::post(tx, &[made])?;
    Ok(made)
}

/// What is due on an invoice: the day and what is open.
fn dues(tx: &mut Tx, id: i64) -> Res<Vec<(Option<String>, String)>> {
    let mut found = Vec::new();
    for line in tx.links(MODEL, id, "line_ids")? {
        if tx.text(LINE, line, "kind")? == "due" {
            let day = tx.date(LINE, line, "due")?.map(|day| day.to_string());
            found.push((day, tx.dec(LINE, line, "residual_currency")?.to_string()));
        }
    }
    Ok(found)
}

#[test]
fn it_is_owed_and_paid_last() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        for (kind, sign) in [(Kind::SaleInvoice, ""), (Kind::PurchaseBill, "-")] {
            let id = held(tx, kind, partner)?;
            let all = dues(tx, id)?;
            assert_eq!(all.len(), 2);
            assert!(all[0].0.is_some());
            assert_eq!(all[0].1, format!("{sign}1050000"));
            assert_eq!(all[1], (None, format!("{sign}50000")));
            assert_eq!(tx.dec(MODEL, id, "held_open")?, dec("50000"));
            // A part of the money goes to what is due first.
            pay(tx, &[id], vals! { "amount" => dec("400000") })?;
            assert_eq!(dues(tx, id)?[1].1, format!("{sign}50000"));
            pay(tx, &[id], vals! {})?;
            assert_eq!(standing(tx, id)?.2, "50000");
            assert_eq!(standing(tx, id)?.3, "partial");
            assert_eq!(tx.date(MODEL, id, "next_due")?, None);
            // Nothing else is left, so that is what is paid now.
            pay(tx, &[id], vals! {})?;
            assert_eq!(standing(tx, id)?.3, "paid");
            assert_eq!(tx.dec(MODEL, id, "held_open")?, Dec::ZERO);
        }
        Ok(())
    })
}

#[test]
fn who_pays_more_than_is_due_pays_what_is_held_back() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let id = held(tx, Kind::SaleInvoice, partner)?;
        pay(tx, &[id], vals! { "amount" => dec("1070000") })?;
        assert_eq!(standing(tx, id)?.2, "30000");
        assert_eq!(tx.dec(MODEL, id, "held_open")?, dec("30000"));
        Ok(())
    })
}

#[test]
fn the_day_comes_later_and_leaves_the_books_alone() -> Res<()> {
    let mut office = Office::new()?;
    let id = office.run(|tx| {
        let partner = partner(tx, "가온상사")?;
        held(tx, Kind::SaleInvoice, partner)
    })?;
    let views = &office.views;
    office.db.run(&Ctx::system(), |tx| {
        let books = ledger(tx, id)?;
        let on = |date: &str| vals! { "on" => day(date) };
        let ageing = |tx: &mut Tx, date: &str| -> Res<String> {
            Ok(format!(
                "{:?}",
                report(tx, views, "account.receivable", on(date))?
            ))
        };
        // Years later it still isn't late.
        assert!(ageing(tx, "2030-01-01")?.contains("50000"));
        let early = tx.attempt(|tx| entry::release(tx, &[id], day("2026-11-01")));
        assert!(refusal(early).contains("작성일"));
        assert_eq!(entry::release(tx, &[id], day("2026-12-01"))?, 1);
        assert_eq!(ledger(tx, id)?, books);
        assert_eq!(tx.dec(MODEL, id, "held_open")?, Dec::ZERO);
        assert_eq!(dues(tx, id)?[1].0, None);
        // Now the whole of it is asked for.
        pay(tx, &[id], vals! {})?;
        assert_eq!(standing(tx, id)?.3, "paid");
        let none = tx.run_action(
            MODEL,
            "release",
            &[id],
            &vals! { "date" => day("2027-01-01") },
        );
        assert!(!refusal(none).starts_with("not refused"));
        Ok(())
    })?;
    office.db.audit()
}

#[test]
fn only_an_open_draft_can_say_how_much() -> Res<()> {
    let mut db = books()?;
    let id = db.run(&Ctx::system(), |tx| {
        let partner = partner(tx, "가온상사")?;
        draft(
            tx,
            Kind::SaleInvoice,
            partner,
            "2026-11-02",
            vec![item("설비", "1", "1000")],
        )
    })?;
    for wrong in ["-1", "1101"] {
        let set = db.run(&Ctx::system(), |tx| tx.set(MODEL, id, "held", dec(wrong)));
        assert!(refusal(set).contains("합계보다 클 수 없습니다"), "{wrong}");
    }
    db.run(&Ctx::system(), |tx| {
        tx.set(MODEL, id, "held", dec("1100"))?;
        entry::post(tx, &[id])?;
        assert_eq!(dues(tx, id)?, [(None, "1100".to_string())]);
        Ok(())
    })?;
    let set = db.run(&Ctx::system(), |tx| tx.set(MODEL, id, "held", dec("1")));
    assert!(refusal(set).contains("전기한 송장의 유보금은"));
    db.audit()
}

/// In another currency both parts together are still what the invoice is worth in ours.
#[test]
fn it_is_held_back_in_the_currency_of_the_invoice() -> Res<()> {
    run(|tx| {
        let dollar = currency(tx, "USD")?;
        tx.set("res.currency", dollar, "active", true)?;
        rate(tx, "USD", "2026-11-01", "1333.33")?;
        let partner = partner(tx, "Sample Trading")?;
        let vals = vals! {
            "partner_id" => partner, "invoice_date" => day("2026-11-02"), "currency_id" => dollar,
            "held" => dec("33.33"),
        };
        let free = tax(tx, "sale_zero")?;
        let mut line = item("설비", "1", "1000.01");
        line.put("tax_ids", vec![free]);
        let id = app_account::invoice::create(tx, Kind::SaleInvoice, vals, vec![line])?;
        entry::post(tx, &[id])?;
        assert_eq!(dues(tx, id)?[0].1, "966.68");
        assert_eq!(dues(tx, id)?[1].1, "33.33");
        let own = tx.links(MODEL, id, "line_ids")?;
        assert_eq!(tx.sum(LINE, &own, "debit")?, tx.sum(LINE, &own, "credit")?);
        Ok(())
    })
}

#[test]
fn a_refund_of_the_whole_takes_it_back() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let id = held(tx, Kind::SaleInvoice, partner)?;
        tx.run_action(
            MODEL,
            "reverse",
            &[id],
            &vals! { "mode" => "now", "date" => day("2026-12-03"), "reason" => "반품" },
        )?;
        assert_eq!(standing(tx, id)?.3, "reversed");
        assert_eq!(tx.dec(MODEL, id, "held_open")?, Dec::ZERO);
        Ok(())
    })
}
