//! The difference between the price of the order and that of the bill, on the clearing account.

use crate::agreement::holds;
use crate::setup::*;
use app_account::entry;
use app_purchase::bill::{What, create};
use mbase::{Dec, Res};
use mkernel::*;

const TODAY: &str = "2026-12-24";

fn bill(tx: &mut Tx, order: i64, what: What, price: &str) -> Res<i64> {
    let made = create(tx, &[order], what, Some(day(TODAY)), "")?[0];
    for item in tx.links(MOVE, made, "item_ids")? {
        tx.set(ITEM, item, "unit_price", dec(price))?;
    }
    entry::post(tx, &[made])?;
    Ok(made)
}

/// The balance of the account with this code.
fn balance(tx: &mut Tx, code: &str) -> Res<Dec> {
    let own = field("account_id.code")
        .eq(code)
        .and(field("state").eq("posted"));
    let own = tx.search(ITEM, own)?;
    tx.sum(ITEM, &own, "balance")
}

/// What is on the clearing account, and on that for price differences. Receipts aren't in the ledger here, so that the
/// clearing account shows their value when they are billed.
fn books(tx: &mut Tx) -> Res<[String; 2]> {
    Ok([
        balance(tx, "2090")?.to_string(),
        balance(tx, "5040")?.to_string(),
    ])
}

fn bought(tx: &mut Tx, price: &str) -> Res<i64> {
    let shop = vendor(tx, "가온지업")?;
    let paper = product(tx, "도화지", "90")?;
    ordered(tx, shop, &[(paper, "10", price)])
}

#[test]
fn a_dearer_bill_costs_the_difference() -> Res<()> {
    run(|tx| {
        let order = bought(tx, "100")?;
        receive(tx, order, &["10"])?;
        let made = bill(tx, order, What::Owed, "103")?;
        assert_eq!(books(tx)?, ["1000", "30"]);
        let gap = tx.links(MOVE, made, "gap_entry_ids")?;
        assert_eq!(gap.len(), 1);
        // Taking the bill back takes the difference back too.
        tx.run_action(MOVE, "reset", &[made], &Vals::new())?;
        assert_eq!(books(tx)?, ["0", "0"]);
        entry::post(tx, &[made])?;
        assert_eq!(books(tx)?, ["1000", "30"]);
        // It isn't somebody's to undo.
        let own = gap.first().copied().unwrap();
        for action in tx.actions(MOVE, own)? {
            assert!(!["reset", "reverse"].contains(&action.name.as_str()));
        }
        for action in ["reset", "reverse"] {
            let result = tx.attempt(|tx| tx.run_action(MOVE, action, &gap, &Vals::new()));
            assert!(result.is_err(), "{action}");
        }
        holds(tx)
    })
}

/// Whoever adds up what an order has cost finds the difference by its line. It isn't among what is cleared.
#[test]
fn the_difference_names_the_line_of_the_order() -> Res<()> {
    run(|tx| {
        let order = bought(tx, "100")?;
        receive(tx, order, &["10"])?;
        let made = bill(tx, order, What::Owed, "103")?;
        let line = lines(tx, order)?[0];
        let gap = tx.links(MOVE, made, "gap_entry_ids")?[0];
        for own in tx.links(MOVE, gap, "line_ids")? {
            let is_cost = tx.text(ITEM, own, "account_id.code")? == "5040";
            let of = tx.link(ITEM, own, app_purchase::gap::COST)?;
            let clears = tx.link(ITEM, own, "gap_line_id")?;
            assert_eq!(of, is_cost.then_some(line));
            assert_eq!(clears, (!is_cost).then_some(line));
        }
        holds(tx)
    })
}

/// When a program does both in one go, the bill must not take the goods for missing.
#[test]
fn a_receipt_and_its_bill_at_once_make_one_entry() -> Res<()> {
    run(|tx| {
        let order = bought(tx, "100")?;
        tx.together(|tx| {
            receive(tx, order, &["10"])?;
            bill(tx, order, What::Owed, "103")
        })?;
        assert_eq!(books(tx)?, ["1000", "30"]);
        let gaps = field("line_ids").any(field("gap_line_id").is_set());
        assert_eq!(tx.count(MOVE, gaps)?, 1);
        holds(tx)
    })
}

/// The bill keeps the account it began with, so what is cleared has to be found there too.
#[test]
fn a_category_may_change_its_account_right_after_the_bill() -> Res<()> {
    run(|tx| {
        let order = bought(tx, "100")?;
        let made = tx.together(|tx| {
            let made = bill(tx, order, What::Ordered, "103")?;
            let other =
                vals! { "code" => "2099", "name" => "다른 정산", "type" => "current_liability" };
            let other = tx.create("account.account", other)?;
            for category in tx.search("product.category", Domain::All)? {
                tx.set("product.category", category, "transit_id", other)?;
            }
            Ok(made)
        })?;
        for item in tx.links(MOVE, made, "item_ids")? {
            assert_eq!(tx.text(ITEM, item, "account_id.code")?, "2090");
            assert!(tx.flag(ITEM, item, "clears_receipt")?);
        }
        holds(tx)
    })
}

#[test]
fn it_does_not_matter_what_comes_first() -> Res<()> {
    run(|tx| {
        let order = bought(tx, "100")?;
        bill(tx, order, What::Ordered, "97")?;
        assert_eq!(books(tx)?, ["970", "0"]);
        receive(tx, order, &["4"])?;
        assert_eq!(books(tx)?, ["982", "-12"]);
        receive(tx, order, &["6"])?;
        assert_eq!(books(tx)?, ["1000", "-30"]);
        holds(tx)
    })
}

#[test]
fn only_what_came_and_is_billed_is_compared() -> Res<()> {
    run(|tx| {
        let order = bought(tx, "100")?;
        receive(tx, order, &["10"])?;
        let made = create(tx, &[order], What::Owed, Some(day(TODAY)), "")?[0];
        let item = tx.links(MOVE, made, "item_ids")?[0];
        let vals = vals! { "quantity" => 3, "unit_price" => 110 };
        tx.write(ITEM, &[item], vals)?;
        entry::post(tx, &[made])?;
        assert_eq!(books(tx)?, ["300", "30"]);
        bill(tx, order, What::Owed, "100")?;
        assert_eq!(books(tx)?, ["1000", "30"]);
        holds(tx)
    })
}

#[test]
fn another_rate_is_a_difference_too() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "Moon Paper")?;
        let dollar = rate(tx, "USD", "2026-12-01", "1400")?;
        tx.set("res.partner", shop, "purchase_currency_id", dollar)?;
        let paper = product(tx, "도화지", "90")?;
        let order = ordered(tx, shop, &[(paper, "10", "2")])?;
        receive(tx, order, &["10"])?;
        rate(tx, "USD", TODAY, "1450")?;
        bill(tx, order, What::Owed, "2")?;
        assert_eq!(books(tx)?, ["28000", "1000"]);
        holds(tx)
    })
}

#[test]
fn a_price_with_tax_in_it_leaves_nothing() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let order = order(tx, shop, &[(paper, "3", "100")])?;
        let line = lines(tx, order)?[0];
        let tax = tx.xid("account.tax/purchase_included")?;
        tx.set(LINE, line, "tax_ids", vec![tax])?;
        confirm(tx, order)?;
        receive(tx, order, &["1"])?;
        receive(tx, order, &["2"])?;
        bill(tx, order, What::Owed, "100")?;
        assert_eq!(standing(tx, order)?, ["confirmed", "full", "billed"]);
        // Three single won were rounded another way than the three together.
        holds(tx)
    })
}

#[test]
fn what_goes_back_is_settled_with_the_refund() -> Res<()> {
    run(|tx| {
        let order = bought(tx, "100")?;
        let came = receive(tx, order, &["10"])?;
        bill(tx, order, What::Owed, "103")?;
        send_back(tx, came, "10")?;
        bill(tx, order, What::Owed, "103")?;
        assert_eq!(books(tx)?, ["0", "0"]);
        holds(tx)
    })
}

#[test]
fn a_closed_month_stays_closed() -> Res<()> {
    run(|tx| {
        let order = bought(tx, "100")?;
        receive(tx, order, &["10"])?;
        let made = create(tx, &[order], What::Owed, Some(day("2026-11-20")), "")?[0];
        let item = tx.links(MOVE, made, "item_ids")?[0];
        tx.set(ITEM, item, "unit_price", 120)?;
        entry::post(tx, &[made])?;
        let settings = tx.find("account.settings", Domain::All)?.unwrap();
        tx.set("account.settings", settings, "lock_date", day("2026-11-30"))?;
        let gap = tx.links(MOVE, made, "gap_entry_ids")?[0];
        assert_eq!(tx.date(MOVE, gap, "date")?, Some(day("2026-11-20")));
        let refund = tx.run_action(MOVE, "reverse", &[made], &vals! { "date" => day(TODAY) });
        refund?;
        assert_eq!(books(tx)?, ["0", "0"]);
        Ok(())
    })
}
