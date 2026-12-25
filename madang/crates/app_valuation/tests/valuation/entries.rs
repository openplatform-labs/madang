//! What each kind of change does to the accounts, in a company that only has a warehouse and books.

use crate::books::{agrees, balance, plain};
use crate::shared::{MOVE, dec, product, refusal};
use app_stock::complete;
use app_stock::plan::{Plan, Want, create};
use app_stock::transfer::Kind;
use app_stock::{count, returns, shift, value};
use mbase::{Dec, Res};
use mkernel::*;

fn run(work: fn(&mut Tx) -> Res<()>) -> Res<()> {
    let mut db = plain()?;
    db.run(&Ctx::system(), work)?;
    db.run(&Ctx::system(), agrees)?;
    db.audit()
}

/// So many pieces come in or go out today.
pub fn travel(tx: &mut Tx, kind: Kind, product: i64, quantity: &str, cost: &str) -> Res<i64> {
    let today = tx.today();
    let plan = Plan {
        kind,
        warehouse: tx.find("stock.warehouse", Domain::All)?.unwrap(),
        partner: None,
        date: today,
        origin: String::new(),
        set: Vals::new(),
        wants: vec![Want {
            product,
            quantity: dec(quantity),
            unit: tx.link("product.product", product, "unit_id")?.unwrap(),
            set: vals! { "unit_cost" => dec(cost) },
        }],
    };
    let transfer = create(tx, &plan)?.unwrap();
    complete::complete(tx, transfer, today)?;
    Ok(transfer)
}

/// Stock, clearing, cost of sales, differences of counts.
fn books(tx: &mut Tx) -> Res<[String; 4]> {
    Ok([
        balance(tx, "1210")?.to_string(),
        balance(tx, "2090")?.to_string(),
        balance(tx, "5010")?.to_string(),
        balance(tx, "5030")?.to_string(),
    ])
}

fn back(tx: &mut Tx, transfer: i64, quantity: &str) -> Res<()> {
    let moves = tx.links("stock.transfer", transfer, "move_ids")?;
    let back = returns::create(tx, transfer, &[(moves[0], dec(quantity))])?;
    let today = tx.today();
    complete::complete(tx, back, today)?;
    Ok(())
}

#[test]
fn goods_come_and_go() -> Res<()> {
    run(|tx| {
        let paper = product(tx, "도화지", "90")?;
        let came = travel(tx, Kind::In, paper, "10", "100")?;
        assert_eq!(books(tx)?, ["1000", "-1000", "0", "0"]);
        let went = travel(tx, Kind::Out, paper, "4", "0")?;
        assert_eq!(books(tx)?, ["600", "-1000", "400", "0"]);
        back(tx, went, "1")?;
        assert_eq!(books(tx)?, ["700", "-1000", "300", "0"]);
        back(tx, came, "2")?;
        assert_eq!(books(tx)?, ["500", "-800", "300", "0"]);
        // One entry for each of the four, and each says what it is about.
        let own = field(app_valuation::OWN).eq(true);
        assert_eq!(tx.count(MOVE, own)?, 4);
        let row = tx.links("stock.transfer", went, "value_ids")?[0];
        let entry = tx.link(value::MODEL, row, "entry_id")?.unwrap();
        assert_eq!(tx.text(MOVE, entry, "state")?, "posted");
        assert_eq!(
            tx.text(MOVE, entry, "origin")?,
            tx.text("stock.transfer", went, "name")?
        );
        let line = tx.links(MOVE, entry, "line_ids")?[0];
        let name = tx.text("account.move.line", line, "name")?;
        assert_eq!(name, "출고: 도화지 4 개");
        Ok(())
    })
}

#[test]
fn counts_and_waste_are_a_difference() -> Res<()> {
    run(|tx| {
        let paper = product(tx, "도화지", "90")?;
        travel(tx, Kind::In, paper, "10", "100")?;
        let quant = tx.find("stock.quant", field("product_id").eq(paper))?;
        let quant = quant.unwrap();
        let place = tx.link("stock.quant", quant, "location_id")?.unwrap();
        let today = tx.today();
        let id = count::plan(tx, place)?[0];
        count::enter(tx, id, dec("12"))?;
        count::post(tx, id, today)?;
        assert_eq!(books(tx)?, ["1200", "-1000", "0", "-200"]);
        let scrap = app_stock::location::scrap(tx)?;
        shift::shift(tx, quant, scrap, dec("3"), today, "젖음")?;
        assert_eq!(books(tx)?, ["900", "-1000", "0", "100"]);
        Ok(())
    })
}

#[test]
fn a_new_cost_is_an_expense_at_once() -> Res<()> {
    run(|tx| {
        let paper = product(tx, "도화지", "90")?;
        travel(tx, Kind::In, paper, "10", "100")?;
        let company = tx.xid("base.company")?;
        let today = tx.today();
        tx.in_company(Some(company), |tx| {
            value::revalue(tx, paper, dec("80"), today, "시세")
        })?;
        assert_eq!(books(tx)?, ["800", "-1000", "200", "0"]);
        Ok(())
    })
}

/// Something is sold before it is there, and turns out dearer than thought.
#[test]
fn a_correction_goes_to_the_cost_of_sales() -> Res<()> {
    run(|tx| {
        let company = tx.xid("base.company")?;
        tx.set("res.company", company, "allows_negative", true)?;
        let paper = product(tx, "도화지", "90")?;
        travel(tx, Kind::Out, paper, "4", "0")?;
        assert_eq!(books(tx)?, ["-360", "0", "360", "0"]);
        travel(tx, Kind::In, paper, "10", "100")?;
        assert_eq!(books(tx)?, ["600", "-1000", "400", "0"]);
        Ok(())
    })
}

#[test]
fn goods_without_a_cost_make_no_entry() -> Res<()> {
    run(|tx| {
        let gift = product(tx, "견본", "0")?;
        travel(tx, Kind::In, gift, "10", "0")?;
        assert_eq!(tx.count(MOVE, Domain::All)?, 0);
        // Nor what isn't counted, or only changes its place.
        let vals = vals! { "name" => "끈", "is_stocked" => false, "cost" => 5 };
        let string = tx.create("product.product", vals)?;
        travel(tx, Kind::In, string, "10", "7")?;
        assert_eq!(tx.count(MOVE, Domain::All)?, 0);
        Ok(())
    })
}

#[test]
fn a_product_takes_its_value_to_another_account() -> Res<()> {
    run(|tx| {
        let paper = product(tx, "도화지", "90")?;
        travel(tx, Kind::In, paper, "10", "100")?;
        let vals = vals! { "code" => "1219", "name" => "원재료", "type" => "inventory" };
        let account = tx.create("account.account", vals)?;
        let goods = tx.xid("base.category/goods")?;
        let vals = vals! { "name" => "원재료", "parent_id" => goods, "stock_id" => account };
        let category = tx.create("product.category", vals)?;
        tx.set("product.product", paper, "category_id", category)?;
        assert_eq!(books(tx)?[0], "0");
        assert_eq!(balance(tx, "1219")?, dec("1000"));
        assert_eq!(
            tx.dec("product.category", category, "stock_worth")?,
            dec("1000")
        );
        assert_eq!(
            tx.dec("product.category", goods, "stock_worth")?,
            dec("1000")
        );
        // What goes out leaves the new account.
        travel(tx, Kind::Out, paper, "4", "0")?;
        assert_eq!(balance(tx, "1219")?, dec("600"));
        tx.set("product.category", category, "stock_id", Value::Null)?;
        assert_eq!(books(tx)?[0], "600");
        assert_eq!(balance(tx, "1219")?, Dec::ZERO);
        Ok(())
    })
}

#[test]
fn without_an_account_nothing_moves() -> Res<()> {
    run(|tx| {
        let paper = product(tx, "도화지", "90")?;
        let goods = tx.xid("base.category/goods")?;
        tx.set("product.category", goods, "transit_id", Value::Null)?;
        let words = refusal(tx.attempt(|tx| travel(tx, Kind::In, paper, "10", "100")));
        assert!(words.contains("미착 정산 계정이 없습니다"), "{words}");
        assert_eq!(tx.count(value::MODEL, Domain::All)?, 0);
        Ok(())
    })
}

#[test]
fn the_entries_belong_to_the_stock() -> Res<()> {
    run(|tx| {
        let paper = product(tx, "도화지", "90")?;
        travel(tx, Kind::In, paper, "10", "100")?;
        let entry = tx.find(MOVE, field(app_valuation::OWN).eq(true))?.unwrap();
        for action in ["reset", "reverse"] {
            let result = tx.attempt(|tx| tx.run_action(MOVE, action, &[entry], &Vals::new()));
            assert!(result.is_err(), "{action}");
        }
        for action in tx.actions(MOVE, entry)? {
            assert!(!["reset", "reverse"].contains(&action.name.as_str()));
        }
        assert!(tx.attempt(|tx| tx.delete(MOVE, &[entry])).is_err());
        Ok(())
    })
}

#[test]
fn a_closed_month_takes_no_entry() -> Res<()> {
    run(|tx| {
        let settings = tx.find("account.settings", Domain::All)?.unwrap();
        let closed = tx.today().add_days(-5)?;
        tx.set("account.settings", settings, "lock_date", closed)?;
        let paper = product(tx, "도화지", "90")?;
        let transfer = travel(tx, Kind::In, paper, "10", "100")?;
        let date = tx.today().add_days(-20)?;
        let moves = tx.links("stock.transfer", transfer, "move_ids")?;
        let back = returns::create(tx, transfer, &[(moves[0], dec("1"))])?;
        // The warehouse notes when it was, the books take the first day that is open.
        complete::complete(tx, back, date)?;
        let row = tx.links("stock.transfer", back, "value_ids")?[0];
        assert_eq!(tx.date(value::MODEL, row, "date")?, Some(date));
        let entry = tx.link(value::MODEL, row, "entry_id")?.unwrap();
        assert_eq!(tx.date(MOVE, entry, "date")?, Some(closed.add_days(1)?));
        Ok(())
    })
}
