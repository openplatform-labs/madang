//! Taking back what was posted, and matching by hand.

use crate::setup::*;
use app_account::entry::{self, Kind, LINE, MODEL};
use app_account::matching;
use mbase::{Dec, Res};
use mkernel::*;

fn reverse(tx: &mut Tx, id: i64, mode: &str) -> Res<i64> {
    let args = vals! { "mode" => mode, "date" => day("2026-12-03"), "reason" => "반품" };
    match tx.run_action(MODEL, "reverse", &[id], &args)? {
        Outcome::Open { id, .. } => Ok(id),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_refund_settles_the_invoice_at_once() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let id = posted(tx, Kind::SaleInvoice, partner, "2026-11-01", "1005")?;
        let refund = reverse(tx, id, "now")?;
        let wanted = [
            ("4010", "1005", "0"),
            ("2050", "101", "0"),
            ("1110", "0", "1106"),
        ];
        assert_eq!(ledger(tx, refund)?, lines(&wanted));
        assert_eq!(tx.text(MODEL, refund, "kind")?, "sale_refund");
        assert_eq!(tx.link(MODEL, refund, "reversed_id")?, Some(id));
        assert_eq!(tx.links(MODEL, id, "reversal_ids")?, [refund]);
        // Nobody has paid it, so it doesn't say so.
        assert_eq!(standing(tx, id)?.3, "reversed");
        assert_eq!(standing(tx, refund)?.2, "0");
        assert_eq!(tx.dec("res.partner", partner, "receivable")?, Dec::ZERO);
        Ok(())
    })
}

#[test]
fn a_part_can_be_refunded_from_a_draft() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let items = vec![item("책상", "3", "1000")];
        let id = draft(tx, Kind::PurchaseBill, partner, "2026-11-01", items)?;
        entry::post(tx, &[id])?;
        let refund = reverse(tx, id, "draft")?;
        assert_eq!(tx.text(MODEL, refund, "state")?, "draft");
        assert_eq!(tx.text(MODEL, refund, "note")?, "반품");
        assert_eq!(standing(tx, id)?.3, "not_paid");
        let item = tx.links(MODEL, refund, "item_ids")?[0];
        tx.set(LINE, item, "quantity", dec("1"))?;
        entry::post(tx, &[refund])?;
        assert_eq!(standing(tx, id)?.2, "2200");
        assert_eq!(standing(tx, id)?.3, "partial");
        assert_eq!(tx.dec("res.partner", partner, "payable")?, dec("2200"));
        Ok(())
    })
}

/// What was paid already comes back: the refund stays open for the partner.
#[test]
fn a_refund_of_a_paid_invoice_stays_open() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let id = posted(tx, Kind::SaleInvoice, partner, "2026-11-01", "1000")?;
        pay(tx, &[id], vals! { "date" => day("2026-11-05") })?;
        let refund = reverse(tx, id, "now")?;
        assert_eq!(standing(tx, id)?.3, "paid");
        assert_eq!(standing(tx, refund)?.2, "1100");
        assert_eq!(tx.dec("res.partner", partner, "receivable")?, dec("-1100"));
        let paid = pay(tx, &[refund], vals! {})?;
        assert_eq!(tx.text("account.payment", paid, "direction")?, "out");
        assert_eq!(standing(tx, refund)?.3, "paid");
        Ok(())
    })
}

#[test]
fn a_general_entry_is_taken_back_with_its_sides_exchanged() -> Res<()> {
    run(|tx| {
        let rows = vec![
            vals! { "account_id" => account(tx, "6040")?, "debit" => dec("700") },
            vals! { "account_id" => account(tx, "1010")?, "credit" => dec("700") },
        ];
        let id = entry::create_posted(tx, vals! { "date" => day("2026-11-01") }, rows)?;
        let back = reverse(tx, id, "now")?;
        let wanted = [("6040", "0", "700"), ("1010", "700", "0")];
        assert_eq!(ledger(tx, back)?, lines(&wanted));
        assert_eq!(tx.text(MODEL, back, "origin")?, "GJ/2026/00001");
        // Otherwise the two would no longer add up to nothing.
        let result = tx.attempt(|tx| tx.run_action(MODEL, "reset", &[id], &vals! {}));
        assert!(refusal(result).contains("이미 역분개"));
        Ok(())
    })
}

/// The dialog offers what fits and proposes as much of it as the invoice needs.
#[test]
fn money_is_matched_by_hand_and_taken_back() -> Res<()> {
    run(|tx| {
        let (buyer, other) = (partner(tx, "가온상사")?, partner(tx, "나래물산")?);
        let mut advance = |partner: i64, amount: &str| -> Res<i64> {
            let vals = vals! {
                "direction" => "in", "partner_id" => partner, "amount" => dec(amount),
                "date" => day("2026-11-01"),
            };
            let id = tx.create("account.payment", vals)?;
            tx.run_action("account.payment", "post", &[id], &vals! {})?;
            let entry = tx.link("account.payment", id, "move_id")?.unwrap();
            receivable(tx, entry)
        };
        let (own, foreign) = (advance(buyer, "3000")?, advance(other, "9000")?);
        let id = posted(tx, Kind::SaleInvoice, buyer, "2026-11-02", "5000")?;
        let choose = |line: i64, amount: &str| {
            let row = vals! { "id" => line, "amount" => dec(amount) };
            vals! { "rows" => vec![Cmd::Create(row)] }
        };
        let mut refused = |line: i64, amount: &str| {
            let args = choose(line, amount);
            refusal(tx.attempt(|tx| tx.run_action(MODEL, "match", &[id], &args)))
        };
        assert!(refused(foreign, "100").contains("맞출 수 없는"));
        assert!(refused(own, "3001").contains("남은 금액까지"));
        assert!(refused(own, "0").contains("하나 이상"));
        tx.run_action(MODEL, "match", &[id], &choose(own, "2500"))?;
        assert_eq!(standing(tx, id)?.2, "3000");
        assert_eq!(tx.dec(LINE, own, "residual")?, dec("-500"));
        let made = matches(tx)?;
        let row = vals! { "id" => made[0], "undo" => true };
        let args = vals! { "rows" => vec![Cmd::Create(row)] };
        tx.run_action(MODEL, "unmatch", &[id], &args)?;
        assert_eq!(standing(tx, id)?.3, "not_paid");
        assert_eq!(tx.dec(LINE, own, "residual")?, dec("-3000"));
        assert_eq!(tx.count(matching::MODEL, Domain::All)?, 0);
        Ok(())
    })
}

#[test]
fn only_what_belongs_together_is_matched() -> Res<()> {
    run(|tx| {
        let (buyer, other) = (partner(tx, "가온상사")?, partner(tx, "나래물산")?);
        let invoice = posted(tx, Kind::SaleInvoice, buyer, "2026-11-02", "5000")?;
        let refund = posted(tx, Kind::SaleRefund, other, "2026-11-02", "5000")?;
        let bill = posted(tx, Kind::PurchaseBill, buyer, "2026-11-02", "5000")?;
        let debit = receivable(tx, invoice)?;
        for credit in [receivable(tx, refund)?, line_on(tx, bill, "payable")?] {
            let result = tx.attempt(|tx| matching::pair(tx, debit, credit, None));
            assert!(!refusal(result).starts_with("not refused"));
        }
        assert_eq!(tx.count(matching::MODEL, Domain::All)?, 0);
        Ok(())
    })
}
