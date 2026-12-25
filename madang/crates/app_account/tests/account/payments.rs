use crate::setup::*;
use app_account::entry::{self, Kind, LINE, MODEL};
use app_account::{matching, payment};
use mbase::{Dec, Res};
use mkernel::*;

#[test]
fn money_settles_the_invoice_it_was_paid_for() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let first = posted(tx, Kind::SaleInvoice, partner, "2026-11-02", "10000")?;
        let second = posted(tx, Kind::SaleInvoice, partner, "2026-11-09", "20000")?;
        let paid = pay(
            tx,
            &[second],
            vals! { "amount" => dec("5000"), "date" => day("2026-11-20") },
        )?;
        assert_eq!(tx.text(payment::MODEL, paid, "name")?, "BK/2026/00001");
        let entry = tx.link(payment::MODEL, paid, "move_id")?.unwrap();
        let wanted = [("1020", "5000", "0"), ("1110", "0", "5000")];
        assert_eq!(ledger(tx, entry)?, lines(&wanted));
        assert_eq!(standing(tx, second)?.2, "17000");
        assert_eq!(standing(tx, second)?.3, "partial");
        assert_eq!(standing(tx, first)?.3, "not_paid");
        pay(tx, &[first, second], vals! {})?;
        for id in [first, second] {
            assert_eq!(standing(tx, id)?.2, "0");
            assert_eq!(standing(tx, id)?.3, "paid");
        }
        assert_eq!(tx.dec("res.partner", partner, "receivable")?, Dec::ZERO);
        Ok(())
    })
}

#[test]
fn what_is_short_stays_open_or_goes_to_the_fees() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let id = posted(tx, Kind::SaleInvoice, partner, "2026-11-02", "100000")?;
        let args =
            vals! { "amount" => dec("109000"), "rest" => "close", "memo" => "송금 수수료 뺌" };
        let paid = pay(tx, &[id], args)?;
        let entry = tx.link(payment::MODEL, paid, "move_id")?.unwrap();
        let wanted = [
            ("1020", "109000", "0"),
            ("6160", "1000", "0"),
            ("1110", "0", "110000"),
        ];
        assert_eq!(ledger(tx, entry)?, lines(&wanted));
        assert_eq!(standing(tx, id)?.3, "paid");
        Ok(())
    })
}

/// Too much money isn't lost: it stays open and pays the next invoice.
#[test]
fn an_advance_is_used_for_the_next_invoice() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let id = posted(tx, Kind::SaleInvoice, partner, "2026-11-02", "10000")?;
        let paid = pay(tx, &[id], vals! { "amount" => dec("15000") })?;
        assert_eq!(tx.dec(payment::MODEL, paid, "unmatched")?, dec("4000"));
        assert_eq!(tx.dec("res.partner", partner, "receivable")?, dec("-4000"));
        let next = posted(tx, Kind::SaleInvoice, partner, "2026-12-02", "10000")?;
        tx.run_action(payment::MODEL, "settle", &[paid], &vals! {})?;
        assert_eq!(standing(tx, next)?.2, "7000");
        assert_eq!(tx.dec(payment::MODEL, paid, "unmatched")?, Dec::ZERO);
        Ok(())
    })
}

/// Several partners are paid at once, each with the numbers that it knows.
#[test]
fn a_payment_names_what_it_pays() -> Res<()> {
    run(|tx| {
        let first = partner(tx, "가온상사")?;
        let second = partner(tx, "나래유통")?;
        let ours = posted(tx, Kind::SaleInvoice, first, "2026-11-02", "10000")?;
        let theirs = posted(tx, Kind::PurchaseBill, second, "2026-11-02", "10000")?;
        tx.set(MODEL, theirs, "ref", "나-77")?;
        tx.run_action(MODEL, "pay", &[ours, theirs], &vals! {})?;
        let paid = tx.page(payment::MODEL, &Query::new(Domain::All).order("id"))?;
        let mut memos = Vec::new();
        for id in paid {
            memos.push(tx.text(payment::MODEL, id, "memo")?);
        }
        memos.sort();
        assert_eq!(memos, ["SI/2026/00001", "나-77"]);
        // Nobody waits for what is settled.
        for line in tx.links(MODEL, ours, "line_ids")? {
            assert_eq!(tx.date(LINE, line, "open_due")?, None);
        }
        Ok(())
    })
}

#[test]
fn bills_are_paid_out_and_invoices_paid_in() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let bill = posted(tx, Kind::PurchaseBill, partner, "2026-11-02", "10000")?;
        let wanted = [
            ("6900", "10000", "0"),
            ("1160", "1000", "0"),
            ("2010", "0", "11000"),
        ];
        assert_eq!(ledger(tx, bill)?, lines(&wanted));
        let paid = pay(tx, &[bill], vals! {})?;
        assert_eq!(tx.text(payment::MODEL, paid, "direction")?, "out");
        let entry = tx.link(payment::MODEL, paid, "move_id")?.unwrap();
        let wanted = [("1020", "0", "11000"), ("2010", "11000", "0")];
        assert_eq!(ledger(tx, entry)?, lines(&wanted));
        assert_eq!(standing(tx, bill)?.3, "paid");
        Ok(())
    })
}

#[test]
fn a_payment_goes_back_only_after_its_matches() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let id = posted(tx, Kind::SaleInvoice, partner, "2026-11-02", "10000")?;
        let paid = pay(tx, &[id], vals! {})?;
        let entry = tx.link(payment::MODEL, paid, "move_id")?.unwrap();
        let result = tx.attempt(|tx| tx.run_action(payment::MODEL, "reset", &[paid], &vals! {}));
        assert!(refusal(result).contains("먼저 맞춤을 풀어"));
        let made = matches(tx)?;
        tx.run_action(matching::MODEL, "undo", &made, &vals! {})?;
        assert_eq!(standing(tx, id)?.3, "not_paid");
        tx.run_action(payment::MODEL, "reset", &[paid], &vals! {})?;
        tx.set(payment::MODEL, paid, "amount", dec("9000"))?;
        tx.run_action(payment::MODEL, "post", &[paid], &vals! {})?;
        // The same entry with the same number, and matched anew with the same document.
        assert_eq!(tx.link(payment::MODEL, paid, "move_id")?, Some(entry));
        assert_eq!(tx.text(MODEL, entry, "name")?, "BK/2026/00001");
        assert_eq!(standing(tx, id)?.2, "2000");
        // Nobody changes the entry past the payment.
        let result = tx.attempt(|tx| tx.run_action(MODEL, "reset", &[entry], &vals! {}));
        assert!(!refusal(result).starts_with("not refused"));
        Ok(())
    })
}

/// The entry of a payment that went back stands among the drafts of the morning too, where it is posted with one click.
#[test]
fn a_payment_and_its_entry_are_posted_together() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let id = posted(tx, Kind::SaleInvoice, partner, "2026-11-02", "10000")?;
        let paid = pay(tx, &[id], vals! { "date" => day("2026-11-20") })?;
        let entry = tx.link(payment::MODEL, paid, "move_id")?.unwrap();
        let made = matches(tx)?;
        matching::undo(tx, &made)?;
        tx.run_action(payment::MODEL, "reset", &[paid], &vals! {})?;
        tx.set(payment::MODEL, paid, "amount", dec("4000"))?;

        tx.run_action(MODEL, "post", &[entry], &vals! {})?;
        assert_eq!(tx.text(payment::MODEL, paid, "state")?, "posted");
        assert_eq!(tx.text(MODEL, entry, "name")?, "BK/2026/00001");
        let wanted = [("1020", "4000", "0"), ("1110", "0", "4000")];
        assert_eq!(ledger(tx, entry)?, lines(&wanted));
        assert_eq!(standing(tx, id)?.2, "7000");
        Ok(())
    })
}

#[test]
fn several_partners_get_a_payment_each() -> Res<()> {
    run(|tx| {
        let (one, other) = (partner(tx, "가온상사")?, partner(tx, "나래물산")?);
        let ids = [
            posted(tx, Kind::SaleInvoice, one, "2026-11-02", "10000")?,
            posted(tx, Kind::SaleInvoice, other, "2026-11-02", "20000")?,
            posted(tx, Kind::SaleInvoice, one, "2026-11-03", "30000")?,
        ];
        tx.run_action(MODEL, "pay", &ids, &vals! {})?;
        let payments = tx.page(payment::MODEL, &Query::new(Domain::All).order("amount"))?;
        let mut amounts = Vec::new();
        for id in payments {
            amounts.push(tx.dec(payment::MODEL, id, "amount")?.to_string());
        }
        assert_eq!(amounts, ["22000", "44000"]);
        for id in ids {
            assert_eq!(standing(tx, id)?.3, "paid");
        }
        Ok(())
    })
}

/// A term with two parts: the first one that is due gets the money first.
#[test]
fn parts_are_paid_by_their_days() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let term = tx.xid("account.term/split")?;
        tx.set("res.partner", partner, "payment_term_id", term)?;
        let id = posted(tx, Kind::SaleInvoice, partner, "2026-11-02", "9091")?;
        // 10,000 won and 10 percent more.
        assert_eq!(tx.dec(MODEL, id, "total")?, dec("10000"));
        assert_eq!(tx.date(MODEL, id, "due")?, Some(day("2026-12-02")));
        assert_eq!(tx.date(MODEL, id, "next_due")?, Some(day("2026-11-02")));
        pay(tx, &[id], vals! { "amount" => dec("3500") })?;
        assert_eq!(tx.date(MODEL, id, "next_due")?, Some(day("2026-12-02")));
        let mut open = Vec::new();
        for line in tx.links(MODEL, id, "line_ids")? {
            if tx.text(LINE, line, "kind")? == "due" {
                open.push(tx.dec(LINE, line, "residual")?.to_string());
            }
        }
        assert_eq!(open, ["0", "6500"]);
        Ok(())
    })
}

#[test]
fn a_general_entry_can_be_paid_like_an_invoice_through_matching() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let (sales, owed) = (account(tx, "4010")?, account(tx, "1110")?);
        let rows = vec![
            vals! { "account_id" => owed, "partner_id" => partner, "debit" => dec("7000") },
            vals! { "account_id" => sales, "credit" => dec("7000") },
        ];
        let opening = entry::create_posted(tx, vals! { "date" => day("2026-11-01") }, rows)?;
        let vals = vals! { "partner_id" => partner, "amount" => dec("7000") };
        let paid = tx.create(payment::MODEL, vals)?;
        tx.run_action(payment::MODEL, "post", &[paid], &vals! {})?;
        let paid = tx.link(payment::MODEL, paid, "move_id")?.unwrap();
        let lines = [receivable(tx, opening)?, receivable(tx, paid)?];
        assert_eq!(matching::settle(tx, &lines)?.len(), 1);
        assert!(!tx.flag(LINE, lines[0], "is_open")?);
        Ok(())
    })
}

#[test]
fn a_payment_that_was_posted_says_what_its_entry_says() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let id = posted(tx, Kind::SaleInvoice, partner, "2026-11-02", "10000")?;
        let paid = pay(tx, &[id], vals! {})?;
        for (name, value) in [
            ("role", Value::from("vendor")),
            ("direction", Value::from("out")),
            ("amount", Value::from(dec("9000"))),
            ("date", Value::from(day("2026-11-30"))),
        ] {
            let words = refusal(tx.attempt(|tx| tx.set(payment::MODEL, paid, name, value)));
            assert!(words.contains("먼저 초안으로 되돌려"), "{name}: {words}");
        }
        Ok(())
    })
}

#[test]
fn a_payment_of_nothing_says_what_is_missing() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let result = tx.attempt(|tx| {
            let vals = vals! { "partner_id" => partner, "amount" => dec("0") };
            let paid = tx.create(payment::MODEL, vals)?;
            tx.run_action(payment::MODEL, "post", &[paid], &vals! {})
        });
        assert_eq!(refusal(result), "'금액'은 0보다 커야 합니다.");
        Ok(())
    })
}

/// The documents of a payment are paid by it, so a copy pays none of them again.
#[test]
fn a_copied_payment_is_a_new_draft_without_the_documents() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let id = posted(tx, Kind::SaleInvoice, partner, "2026-11-02", "100000")?;
        let args = vals! { "amount" => dec("109000"), "rest" => "close" };
        let paid = pay(tx, &[id], args)?;
        let copy = tx.copy(payment::MODEL, paid, vals! {})?;
        assert_eq!(tx.text(payment::MODEL, copy, "state")?, "draft");
        assert_eq!(tx.dec(payment::MODEL, copy, "amount")?, dec("109000"));
        assert_eq!(tx.dec(payment::MODEL, copy, "write_off")?, Dec::ZERO);
        assert!(
            tx.links(payment::MODEL, copy, "document_ids")?.is_empty(),
            "the invoice is paid"
        );
        tx.run_action(payment::MODEL, "post", &[copy], &vals! {})?;
        assert_eq!(standing(tx, id)?.3, "paid");
        Ok(())
    })
}
