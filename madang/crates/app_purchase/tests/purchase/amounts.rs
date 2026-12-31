//! Work that the vendor bills in parts of its amount. What is billed and what is left are always the whole.

use crate::setup::*;
use app_account::{entry, invoice};
use app_purchase::bill::{What, create};
use app_purchase::order::steps;
use mbase::Res;
use mkernel::*;

/// Work outside that is billed by its amount.
fn work(tx: &mut Tx) -> Res<i64> {
    let vals = vals! { "name" => "외주 가공", "type" => "service", "purchase_basis" => "amount" };
    tx.create("product.product", vals)
}

/// An order over 26,000,000 for such work.
fn contract(tx: &mut Tx) -> Res<(i64, i64)> {
    let shop = vendor(tx, "가온정밀")?;
    let work = work(tx)?;
    let order = ordered(tx, shop, &[(work, "1", "26000000")])?;
    let line = lines(tx, order)?[0];
    Ok((order, line))
}

/// Billed and still open.
fn money(tx: &mut Tx, line: i64) -> Res<[String; 2]> {
    Ok([
        tx.dec(LINE, line, "billed_amount")?.to_string(),
        tx.dec(LINE, line, "open_amount")?.to_string(),
    ])
}

fn item_of(tx: &mut Tx, bill: i64) -> Res<i64> {
    Ok(tx.links(MOVE, bill, "item_ids")?[0])
}

/// What people do: a draft over the rest, and then the price of this time.
fn bill(tx: &mut Tx, order: i64, price: &str) -> Res<i64> {
    let made = create(tx, &[order], What::Owed, Some(tx.today()), "")?[0];
    let item = item_of(tx, made)?;
    tx.set(ITEM, item, "unit_price", dec(price))?;
    entry::post(tx, &[made])?;
    Ok(made)
}

#[test]
fn nothing_of_the_rest_is_lost() -> Res<()> {
    run(|tx| {
        let (order, line) = contract(tx)?;
        assert_eq!(money(tx, line)?, ["0", "26000000"]);
        assert_eq!(standing(tx, order)?, ["confirmed", "", "to_bill"]);
        let first = bill(tx, order, "10000000")?;
        assert_eq!(tx.text(MOVE, first, "purchase_gaps")?, "");
        assert_eq!(money(tx, line)?, ["10000000", "16000000"]);
        // With tax, as the next bill will be.
        assert_eq!(tx.dec(ORDER, order, "to_bill")?, dec("17600000"));
        bill(tx, order, "5333333")?;
        assert_eq!(money(tx, line)?, ["15333333", "10666667"]);
        let last = create(tx, &[order], What::Owed, Some(tx.today()), "")?[0];
        assert_eq!(tx.dec(MOVE, last, "untaxed")?, dec("10666667"));
        assert_eq!(money(tx, line)?, ["26000000", "0"]);
        assert_eq!(standing(tx, order)?, ["confirmed", "", "billed"]);
        // The quantities stay out of it.
        assert_eq!(progress(tx, line)?, ["1", "0", "0", "0", "0"]);
        Ok(())
    })
}

#[test]
fn refunds_and_cancelled_bills_open_it_again() -> Res<()> {
    run(|tx| {
        let (order, line) = contract(tx)?;
        let first = bill(tx, order, "10000000")?;
        let args = vals! { "mode" => "draft" };
        tx.run_action(MOVE, "reverse", &[first], &args)?;
        let back = tx.find(MOVE, field("reversed_id").eq(first))?.unwrap();
        let item = item_of(tx, back)?;
        // More back than was billed.
        let words = refusal(tx.attempt(|tx| {
            tx.set(ITEM, item, "unit_price", dec("10000001"))?;
            entry::post(tx, &[back])
        }));
        assert!(words.contains("환불할 수 있는 금액"), "{words}");
        tx.set(ITEM, item, "unit_price", dec("3000000"))?;
        entry::post(tx, &[back])?;
        assert_eq!(money(tx, line)?, ["7000000", "19000000"]);
        let draft = create(tx, &[order], What::Owed, Some(tx.today()), "")?;
        assert_eq!(money(tx, line)?, ["26000000", "0"]);
        tx.run_action(MOVE, "cancel", &draft, &Vals::new())?;
        assert_eq!(money(tx, line)?, ["7000000", "19000000"]);
        Ok(())
    })
}

#[test]
fn a_smaller_contract_gives_a_refund() -> Res<()> {
    run(|tx| {
        let (order, line) = contract(tx)?;
        bill(tx, order, "20000000")?;
        tx.set(LINE, line, "unit_price", dec("18000000"))?;
        assert_eq!(money(tx, line)?, ["20000000", "-2000000"]);
        assert_eq!(standing(tx, order)?, ["confirmed", "", "refund"]);
        let back = create(tx, &[order], What::Owed, Some(tx.today()), "")?[0];
        assert_eq!(tx.text(MOVE, back, "kind")?, "purchase_refund");
        assert_eq!(tx.dec(MOVE, back, "untaxed")?, dec("2000000"));
        assert_eq!(money(tx, line)?, ["18000000", "0"]);
        Ok(())
    })
}

#[test]
fn a_bill_over_the_whole_is_told() -> Res<()> {
    run(|tx| {
        let (order, line) = contract(tx)?;
        let made = bill(tx, order, "27000000")?;
        assert_eq!(money(tx, line)?, ["27000000", "-1000000"]);
        let words = tx.text(MOVE, made, "purchase_gaps")?;
        assert!(words.contains("26,000,000 → 27,000,000"), "{words}");
        Ok(())
    })
}

/// The mistake that this is for: the quantity says that all is billed, and the rest is gone. The bill says what to do,
/// and then the rest is there again.
#[test]
fn an_order_can_turn_to_amounts_after_the_first_bill() -> Res<()> {
    run(|tx| {
        let (order, line) = contract(tx)?;
        tx.set(LINE, line, "basis", "ordered")?;
        let made = bill(tx, order, "10000000")?;
        assert_eq!(standing(tx, order)?, ["confirmed", "", "billed"]);
        let words = tx.text(MOVE, made, "purchase_gaps")?;
        assert!(words.contains("'금액으로'"), "{words}");
        tx.set(LINE, line, "basis", "amount")?;
        assert_eq!(money(tx, line)?, ["10000000", "16000000"]);
        assert_eq!(standing(tx, order)?, ["confirmed", "", "to_bill"]);
        assert_eq!(tx.text(MOVE, made, "purchase_gaps")?, "");
        let words = refusal(tx.attempt(|tx| tx.set(LINE, line, "basis", "ordered")));
        assert!(words.contains("그만둘 수 없습니다"), "{words}");
        Ok(())
    })
}

#[test]
fn only_work_is_billed_by_its_amount() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온정밀")?;
        let paper = product(tx, "도화지", "90")?;
        let order = ordered(tx, shop, &[(paper, "10", "100")])?;
        let line = lines(tx, order)?[0];
        let words = refusal(tx.attempt(|tx| tx.set(LINE, line, "basis", "amount")));
        assert!(words.contains("물품은 금액으로"), "{words}");
        let words =
            refusal(tx.attempt(|tx| tx.set("product.product", paper, "purchase_basis", "amount")));
        assert!(words.contains("서비스에만"), "{words}");
        let (_, line) = contract(tx)?;
        let words = refusal(tx.attempt(|tx| tx.set(LINE, line, "basis", "received")));
        assert!(words.contains("입고가 없습니다"), "{words}");
        let account = tx.xid("account.tax/purchase_standard")?;
        let account = tx.link("account.tax", account, "account_id")?;
        let each = vals! {
            "name" => "개당 부담금", "use" => "purchase", "kind" => "fixed", "amount" => 100,
            "account_id" => account,
        };
        let each = tx.create("account.tax", each)?;
        let words = refusal(tx.attempt(|tx| tx.set(LINE, line, "tax_ids", vec![each])));
        assert!(words.contains("개수마다"), "{words}");
        Ok(())
    })
}

#[test]
fn a_bill_takes_a_part_of_an_order() -> Res<()> {
    run(|tx| {
        let (order, line) = contract(tx)?;
        let shop = tx.link(ORDER, order, "partner_id")?;
        let vals = vals! { "partner_id" => shop, "invoice_date" => tx.today() };
        let bill = invoice::create(tx, entry::Kind::PurchaseBill, vals, Vec::new())?;
        let mut take = |row: Vals| {
            let args = vals! { "lines" => vec![Cmd::Create(row.set("id", line))] };
            tx.attempt(|tx| tx.run_action(MOVE, "take_orders", &[bill], &args))
        };
        let words = refusal(take(vals! { "quantity" => 1 }));
        assert!(words.contains("'청구 금액'만"), "{words}");
        let words = refusal(take(vals! { "amount" => dec("0.5") }));
        assert!(words.contains("단위로"), "{words}");
        take(vals! { "amount" => 7_000_001 })?;
        assert_eq!(tx.dec(MOVE, bill, "untaxed")?, dec("7000001"));
        assert_eq!(money(tx, line)?, ["7000001", "18999999"]);
        let dollar = rate(tx, "USD", "2026-12-01", "1400")?;
        let words = refusal(tx.attempt(|tx| tx.set(MOVE, bill, "currency_id", dollar)));
        assert!(words.contains("'통화'"), "{words}");
        Ok(())
    })
}

/// By the button: the buyer may not change the draft, so the dialog asks how much it is this time.
#[test]
fn the_buyer_says_how_much_is_billed() -> Res<()> {
    run(|tx| {
        let (order, line) = contract(tx)?;
        let said = |id: i64, amount: &str| {
            let row = vals! { "id" => id, "amount" => dec(amount) };
            vals! { "parts" => vec![Cmd::Create(row)] }
        };
        tx.run_action(ORDER, "bill", &[order], &said(line, "10000000"))?;
        assert_eq!(money(tx, line)?, ["10000000", "16000000"]);
        let (other, foreign) = contract(tx)?;
        let words =
            refusal(tx.attempt(|tx| tx.run_action(ORDER, "bill", &[order], &said(foreign, "1"))));
        assert!(words.contains("바뀐 품목"), "{words}");
        let words =
            refusal(tx.attempt(|tx| tx.run_action(ORDER, "bill", &[order, other], &Vals::new())));
        assert!(words.contains("하나씩"), "{words}");
        let words =
            refusal(tx.attempt(|tx| tx.run_action(ORDER, "bill", &[order], &said(line, "0"))));
        assert!(words.contains("적을 것이 없습니다"), "{words}");
        Ok(())
    })
}

#[test]
fn an_order_is_given_up_once_its_money_is_back() -> Res<()> {
    run(|tx| {
        let (order, _) = contract(tx)?;
        let first = bill(tx, order, "10000000")?;
        let words = refusal(tx.attempt(|tx| steps::cancel(tx, order)));
        assert!(words.contains("먼저 환불"), "{words}");
        tx.run_action(MOVE, "reverse", &[first], &vals! { "mode" => "draft" })?;
        let back = tx.find(MOVE, field("reversed_id").eq(first))?.unwrap();
        let item = item_of(tx, back)?;
        tx.set(ITEM, item, "unit_price", dec("4000000"))?;
        entry::post(tx, &[back])?;
        // One piece was billed and one is back, but not all the money.
        let words = refusal(tx.attempt(|tx| steps::cancel(tx, order)));
        assert!(words.contains("먼저 환불"), "{words}");
        Ok(())
    })
}
