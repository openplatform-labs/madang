//! What can be taken back, how much of it, and on which day.

use crate::setup::*;
use app_account::entry::{self, Kind, LINE, MODEL};
use app_account::{invoice, matching, payment, settings};
use mbase::{Dec, Res};
use mkernel::*;

fn lock(tx: &mut Tx, until: &str) -> Res<()> {
    let company = tx.company().unwrap();
    let settings = settings::of(tx, company)?;
    tx.set(settings::MODEL, settings, "lock_date", day(until))
}

fn reverse(tx: &mut Tx, id: i64, args: Vals) -> Res<i64> {
    match tx.run_action(MODEL, "reverse", &[id], &args)? {
        Outcome::Open { id, .. } => Ok(id),
        other => panic!("{other:?}"),
    }
}

/// What the dialog offers, and with other quantities for its rows in their order.
fn chosen(tx: &mut Tx, id: i64, quantities: &[&str]) -> Res<Vals> {
    let offered = invoice::refundable(tx, id)?;
    assert_eq!(offered.len(), quantities.len());
    let mut rows = Vec::new();
    for ((item, _), quantity) in offered.iter().zip(quantities) {
        rows.push(Cmd::Create(
            vals! { "id" => *item, "quantity" => dec(quantity) },
        ));
    }
    Ok(vals! { "date" => day("2026-12-03"), "rows" => rows })
}

fn entry_of(tx: &mut Tx, paid: i64) -> Res<i64> {
    Ok(tx.link(payment::MODEL, paid, "move_id")?.unwrap())
}

#[test]
fn a_match_of_a_closed_period_stays() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let id = posted(tx, Kind::SaleInvoice, partner, "2026-10-10", "1000")?;
        pay(tx, &[id], vals! { "date" => day("2026-10-20") })?;
        let made = matches(tx)?;
        lock(tx, "2026-10-31")?;
        let row = vals! { "id" => made[0], "undo" => true };
        let rows = vals! { "rows" => vec![Cmd::Create(row)] };
        for (model, action, ids, args) in [
            (matching::MODEL, "undo", made.clone(), vals! {}),
            (MODEL, "unmatch", vec![id], rows),
        ] {
            let words = refusal(tx.attempt(|tx| tx.run_action(model, action, &ids, &args)));
            assert!(words.contains("2026년 10월 20일"), "{words}");
            assert!(words.contains("환불") && words.contains("지급"), "{words}");
        }
        assert_eq!(standing(tx, id)?.3, "paid");
        lock(tx, "2026-10-19")?;
        matching::undo(tx, &made)?;
        assert_eq!(standing(tx, id)?.3, "not_paid");
        Ok(())
    })
}

#[test]
fn the_entry_of_a_payment_takes_the_payment_back_with_it() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let id = posted(tx, Kind::SaleInvoice, partner, "2026-11-02", "1000")?;
        let paid = pay(tx, &[id], vals! { "date" => day("2026-11-20") })?;
        let entry = entry_of(tx, paid)?;
        // Half of a payment is another payment.
        let draft = vals! { "mode" => "draft" };
        let words = refusal(tx.attempt(|tx| tx.run_action(MODEL, "reverse", &[entry], &draft)));
        assert!(words.contains("초안"), "{words}");

        let back = reverse(tx, entry, vals! { "date" => day("2026-12-03") })?;
        assert_eq!(tx.date(MODEL, back, "date")?, Some(day("2026-12-03")));
        assert_eq!(standing(tx, id)?.3, "not_paid");
        assert_eq!(standing(tx, id)?.2, "1100");
        assert_eq!(tx.text(payment::MODEL, paid, "state")?, "reversed");
        assert_eq!(tx.dec(payment::MODEL, paid, "unmatched")?, Dec::ZERO);
        assert_eq!(tx.dec("res.partner", partner, "receivable")?, dec("1100"));

        // There is no way to have the money twice, or to have it back.
        let theirs = matches(tx)?;
        for (model, action, on) in [
            (MODEL, "reverse", entry),
            (MODEL, "reverse", back),
            (MODEL, "reset", back),
            (payment::MODEL, "reset", paid),
            (payment::MODEL, "settle", paid),
            (matching::MODEL, "undo", theirs[0]),
        ] {
            let words = refusal(tx.attempt(|tx| tx.run_action(model, action, &[on], &vals! {})));
            assert!(!words.starts_with("not refused"), "{model} {action}");
        }
        let result = tx.attempt(|tx| tx.set(payment::MODEL, paid, "amount", dec("3")));
        assert!(refusal(result).contains("되돌린"));
        // The customer pays again.
        pay(tx, &[id], vals! {})?;
        assert_eq!(standing(tx, id)?.3, "paid");
        Ok(())
    })
}

/// The difference in the rates was only there because of the payment.
#[test]
fn a_payment_of_a_closed_period_goes_back_on_the_first_open_day() -> Res<()> {
    run(|tx| {
        let usd = currency(tx, "USD")?;
        tx.set("res.currency", usd, "active", true)?;
        rate(tx, "USD", "2026-09-01", "1300")?;
        rate(tx, "USD", "2026-10-15", "1400")?;
        let partner = partner(tx, "Papercrane")?;
        let vals = vals! {
            "partner_id" => partner, "invoice_date" => day("2026-10-01"), "currency_id" => usd,
        };
        let items = vec![item("종이", "1", "100").set("tax_ids", Vec::<i64>::new())];
        let id = invoice::create(tx, Kind::SaleInvoice, vals, items)?;
        entry::post(tx, &[id])?;
        let paid = pay(tx, &[id], vals! { "date" => day("2026-10-20") })?;
        lock(tx, "2026-10-31")?;
        let entry = entry_of(tx, paid)?;
        let back = reverse(tx, entry, vals! { "date" => day("2026-10-20") })?;
        assert_eq!(tx.date(MODEL, back, "date")?, Some(day("2026-11-01")));
        assert_eq!(standing(tx, id)?.2, "100");
        assert_eq!(tx.text(payment::MODEL, paid, "state")?, "reversed");
        for code in ["1020", "7020", "8020"] {
            let own = field("account_id.code")
                .eq(code)
                .and(field("state").eq("posted"));
            let own = tx.search(LINE, own)?;
            assert_eq!(tx.sum(LINE, &own, "balance")?, Dec::ZERO, "{code}");
        }
        assert_eq!(tx.dec("res.partner", partner, "receivable")?, dec("130000"));
        Ok(())
    })
}

#[test]
fn a_general_entry_is_taken_back_once() -> Res<()> {
    run(|tx| {
        let rows = vec![
            vals! { "account_id" => account(tx, "6040")?, "debit" => dec("700") },
            vals! { "account_id" => account(tx, "1010")?, "credit" => dec("700") },
        ];
        let id = entry::create_posted(tx, vals! { "date" => day("2026-11-01") }, rows)?;
        let back = reverse(tx, id, vals! {})?;
        let words = refusal(tx.attempt(|tx| tx.run_action(MODEL, "reverse", &[id], &vals! {})));
        assert!(
            words.contains("이미") && words.contains("GJ/2026/00002"),
            "{words}"
        );
        tx.run_action(MODEL, "reset", &[back], &vals! {})?;
        tx.run_action(MODEL, "cancel", &[back], &vals! {})?;
        reverse(tx, id, vals! {})?;
        Ok(())
    })
}

#[test]
fn the_dialog_offers_what_is_left_to_refund() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let items = vec![item("책상", "3", "1000"), item("의자", "4", "500")];
        let id = draft(tx, Kind::SaleInvoice, partner, "2026-11-01", items)?;
        entry::post(tx, &[id])?;
        let some = chosen(tx, id, &["1", "0"])?;
        let refund = reverse(tx, id, some)?;
        assert_eq!(tx.dec(MODEL, refund, "total")?, dec("1100"));
        assert_eq!(tx.links(MODEL, refund, "item_ids")?.len(), 1);

        let left = invoice::refundable(tx, id)?;
        let left: Vec<Dec> = left.into_iter().map(|(_, left)| left).collect();
        assert_eq!(left, [dec("2"), dec("4")]);
        let more = chosen(tx, id, &["3", "0"])?;
        let words = refusal(tx.attempt(|tx| tx.run_action(MODEL, "reverse", &[id], &more)));
        assert!(words.contains("책상") && words.contains("2까지"), "{words}");
        let nothing = chosen(tx, id, &["0", "0"])?;
        let words = refusal(tx.attempt(|tx| tx.run_action(MODEL, "reverse", &[id], &nothing)));
        assert!(words.contains("환불할 수량"), "{words}");

        // Without a choice it is all of the rest.
        let rest = reverse(tx, id, vals! {})?;
        assert_eq!(tx.dec(MODEL, rest, "total")?, dec("4400"));
        assert_eq!(standing(tx, id)?.3, "reversed");
        assert_eq!(invoice::refundable(tx, id)?, []);
        let words = refusal(tx.attempt(|tx| tx.run_action(MODEL, "reverse", &[id], &vals! {})));
        assert!(words.contains("모두 환불"), "{words}");
        Ok(())
    })
}

/// A draft can say what it likes. Posting it can't.
#[test]
fn a_refund_never_gives_back_more_than_was_invoiced() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let items = vec![item("책상", "3", "1000"), item("의자", "4", "500")];
        let id = draft(tx, Kind::PurchaseBill, partner, "2026-11-01", items)?;
        entry::post(tx, &[id])?;
        let refund = reverse(tx, id, vals! { "mode" => "draft" })?;
        // A draft of everything leaves nothing for another one.
        let words = refusal(tx.attempt(|tx| tx.run_action(MODEL, "reverse", &[id], &vals! {})));
        assert!(words.contains("모두 환불"), "{words}");

        let own = tx.links(MODEL, refund, "item_ids")?;
        let desk = own[0];
        let post = |tx: &mut Tx| refusal(tx.attempt(|tx| entry::post(tx, &[refund])));
        tx.set(LINE, desk, "quantity", dec("4"))?;
        let words = post(tx);
        assert!(words.contains("책상") && words.contains("3까지"), "{words}");
        tx.write(
            LINE,
            &[desk],
            vals! { "quantity" => dec("3"), "unit_price" => dec("1001") },
        )?;
        let words = post(tx);
        assert!(words.contains("책상") && words.contains("3,000"), "{words}");
        tx.set(LINE, desk, "unit_price", dec("1000"))?;
        let extra = item("위로금", "1", "1").set("item_of", refund);
        let extra = tx.create(LINE, extra)?;
        let words = post(tx);
        assert!(words.contains("5,500"), "{words}");
        tx.delete(LINE, &[extra])?;
        let other = tx.create(
            "res.partner",
            vals! { "name" => "나래물산", "type" => "company" },
        )?;
        tx.set(MODEL, refund, "partner_id", other)?;
        assert!(post(tx).contains("거래처"));
        tx.set(MODEL, refund, "partner_id", partner)?;
        for (line, price) in own.iter().zip(["1000", "500"]) {
            tx.set(LINE, *line, "unit_price", dec(price))?;
        }
        entry::post(tx, &[refund])?;
        assert_eq!(standing(tx, id)?.2, "0");

        // The bill can't become smaller than its refund either.
        for matched in matches(tx)? {
            matching::undo(tx, &[matched])?;
        }
        let words = refusal(tx.attempt(|tx| tx.run_action(MODEL, "reset", &[id], &vals! {})));
        assert!(words.contains("환불"), "{words}");
        tx.run_action(MODEL, "reset", &[refund], &vals! {})?;
        tx.run_action(MODEL, "cancel", &[refund], &vals! {})?;
        tx.run_action(MODEL, "reset", &[id], &vals! {})?;
        // Now there is nothing that it could refund.
        tx.run_action(MODEL, "reset", &[refund], &vals! {})?;
        assert!(post(tx).contains("전기"));
        Ok(())
    })
}

/// A price that was wrong is corrected by a line of its own, and all of the goods can still come back.
#[test]
fn a_correction_of_the_price_leaves_less_to_refund() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let items = vec![item("책상", "10", "1000")];
        let id = draft(tx, Kind::SaleInvoice, partner, "2026-11-01", items)?;
        entry::post(tx, &[id])?;
        let less = reverse(tx, id, vals! { "mode" => "draft" })?;
        let own = tx.links(MODEL, less, "item_ids")?;
        tx.delete(LINE, &own)?;
        tx.create(LINE, item("단가 정정", "1", "500").set("item_of", less))?;
        entry::post(tx, &[less])?;
        let words = refusal(tx.attempt(|tx| tx.run_action(MODEL, "reverse", &[id], &vals! {})));
        assert!(words.contains("10,450"), "{words}");
        let some = chosen(tx, id, &["9"])?;
        reverse(tx, id, some)?;
        assert_eq!(standing(tx, id)?.2, "550");
        Ok(())
    })
}

/// Every refund rounds its taxes anew, and together they still come to exactly the invoice.
#[test]
fn refunds_in_parts_come_to_the_whole_invoice() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        for (quantity, price, tax_key, part) in [
            ("3", "5", "sale_standard", "1"),
            ("20", "5", "sale_standard", "1"),
            ("7", "14.5", "sale_standard", "2"),
            ("9", "33.33", "sale_included", "4"),
            ("2.5", "1999", "sale_standard", "0.3"),
        ] {
            let taxes = vec![tax(tx, tax_key)?];
            let items = vec![
                item("풀", quantity, price).set("tax_ids", taxes),
                item("덤", quantity, "0"),
            ];
            let id = draft(tx, Kind::SaleInvoice, partner, "2026-11-01", items)?;
            entry::post(tx, &[id])?;
            let total = tx.dec(MODEL, id, "total")?;
            let mut refunded = Dec::ZERO;
            loop {
                let left = invoice::refundable(tx, id)?;
                if left.is_empty() {
                    break;
                }
                let mut rows = Vec::new();
                for (item, left) in left {
                    let quantity = left.min(dec(part));
                    rows.push(Cmd::Create(vals! { "id" => item, "quantity" => quantity }));
                }
                let refund = reverse(tx, id, vals! { "rows" => rows })?;
                refunded = refunded.add(tx.dec(MODEL, refund, "total")?)?;
                assert!(refunded <= total);
            }
            assert_eq!(refunded, total, "{quantity} for {price}");
            assert_eq!(standing(tx, id)?.2, "0");
        }
        Ok(())
    })
}

#[test]
fn money_is_not_paid_before_its_day() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let id = posted(tx, Kind::SaleInvoice, partner, "2026-11-02", "1000")?;
        let tomorrow = vals! { "date" => day("2026-12-25") };
        let words = refusal(tx.attempt(|tx| tx.run_action(MODEL, "pay", &[id], &tomorrow)));
        assert!(words.contains("2026년 12월 25일"), "{words}");
        let vals = vals! {
            "partner_id" => partner, "amount" => dec("1100"), "date" => day("2026-12-25"),
            "document_ids" => vec![id],
        };
        let planned = tx.attempt(|tx| tx.create(payment::MODEL, vals))?;
        let post = |tx: &mut Tx| tx.run_action(payment::MODEL, "post", &[planned], &vals! {});
        assert!(refusal(tx.attempt(post)).contains("날짜"));
        tx.set(payment::MODEL, planned, "date", day("2026-12-24"))?;
        post(tx)?;
        assert_eq!(standing(tx, id)?.3, "paid");
        Ok(())
    })
}

/// The list of open amounts at the end of a closed period has been handed on, and says the same for ever.
#[test]
fn a_match_after_the_closing_belongs_to_the_open_period() -> Res<()> {
    let mut office = Office::new()?;
    let Office { db, views } = &mut office;
    db.run(&Ctx::system(), |tx| {
        let shop = partner(tx, "가온상사")?;
        let sold = posted(tx, Kind::SaleInvoice, shop, "2026-10-10", "1000")?;
        let vals = vals! {
            "partner_id" => shop, "amount" => dec("1100"), "date" => day("2026-10-20"),
        };
        let paid = tx.create(payment::MODEL, vals)?;
        tx.run_action(payment::MODEL, "post", &[paid], &vals! {})?;
        lock(tx, "2026-11-30")?;
        let at = |tx: &mut Tx, on: &str| {
            let params = vals! { "on" => day(on) };
            let told = report(tx, views, "account.receivable", params)?;
            Ok::<_, mbase::Error>(format!("{:?}", told.rows))
        };
        let before = at(tx, "2026-11-30")?;
        let entry = entry_of(tx, paid)?;
        let (owed, came) = (receivable(tx, sold)?, receivable(tx, entry)?);
        let matched = matching::pair(tx, owed, came, None)?.unwrap();
        let date = tx.date(matching::MODEL, matched, "date")?;
        assert_eq!(date, Some(day("2026-12-01")));
        assert_eq!(at(tx, "2026-11-30")?, before);
        assert_ne!(at(tx, "2026-12-01")?, before);
        matching::undo(tx, &[matched])
    })?;
    db.audit()
}
