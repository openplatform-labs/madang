//! Two companies, and people who may not see each other's work.

use crate::books::{agrees, balance, plain};
use crate::shared::{MOVE, dec, product};
use app_stock::plan::{Plan, Want, create};
use app_stock::transfer::Kind;
use app_stock::{complete, value};
use mbase::{Error, Res};
use mkernel::*;

/// Goods come into the only warehouse of the company in which the transaction works.
fn come(tx: &mut Tx, product: i64, quantity: &str, cost: &str) -> Res<i64> {
    let company = tx.company();
    let today = tx.today();
    let want = Want {
        product,
        quantity: dec(quantity),
        unit: tx.link("product.product", product, "unit_id")?.unwrap(),
        set: vals! { "unit_cost" => dec(cost) },
    };
    let house = tx.find("stock.warehouse", field("company_id").eq(company))?;
    let plan = Plan {
        kind: Kind::In,
        warehouse: house.unwrap(),
        partner: None,
        date: today,
        origin: String::new(),
        set: Vals::new(),
        wants: vec![want],
    };
    let transfer = create(tx, &plan)?.unwrap();
    complete::complete(tx, transfer, today)?;
    Ok(transfer)
}

#[test]
fn each_company_books_its_own_goods() -> Res<()> {
    let mut db = plain()?;
    let (home, sister, paper) = db.run(&Ctx::system(), |tx| {
        let home = tx.xid("base.company")?;
        let sister = tx.create("res.company", vals! { "name" => "자매상사" })?;
        Ok((home, sister, product(tx, "도화지", "90")?))
    })?;
    for (company, quantity) in [(home, "10"), (sister, "3")] {
        db.run(&Ctx::system(), |tx| {
            tx.in_company(Some(company), |tx| come(tx, paper, quantity, "100"))
        })?;
    }
    db.run(&Ctx::system(), |tx| {
        for (company, worth) in [(home, "1000"), (sister, "300")] {
            let booked = app_valuation::balances(tx, paper, company)?;
            assert_eq!(booked.into_values().collect::<Vec<_>>(), [dec(worth)]);
        }
        // One new account for both, but an entry for each.
        let own = field(app_valuation::OWN).eq(true);
        let before = tx.count(MOVE, own.clone())?;
        let vals = vals! { "code" => "1219", "name" => "원재료", "type" => "inventory" };
        let account = tx.create("account.account", vals)?;
        let goods = tx.xid("base.category/goods")?;
        tx.set("product.category", goods, "stock_id", account)?;
        assert_eq!(tx.count(MOVE, own)?, before + 2);
        assert_eq!(balance(tx, "1219")?, dec("1300"));
        assert_eq!(balance(tx, "1210")?, dec("0"));
        agrees(tx)
    })?;
    db.audit()
}

#[test]
fn the_warehouse_needs_no_right_to_the_books() -> Res<()> {
    let mut db = plain()?;
    let (keeper, paper) = db.run(&Ctx::system(), |tx| {
        let group = field("code").eq(app_stock::USER);
        let group = tx.find("res.groups", group)?.unwrap();
        let vals = vals! {
            "name" => "창고", "login" => "keeper", "password" => "x",
            "group_ids" => vec![group],
        };
        Ok((tx.create("res.users", vals)?, product(tx, "도화지", "90")?))
    })?;
    let keeper = Ctx::user(keeper);
    let transfer = db.run(&keeper, |tx| come(tx, paper, "10", "100"))?;
    db.run(&keeper, |tx| {
        // It is booked, but the keeper sees neither the entry nor what the goods are worth.
        let entries = tx.attempt(|tx| tx.search(MOVE, Domain::All));
        assert!(
            matches!(&entries, Err(Error::Access(_))) || entries.as_ref().is_ok_and(Vec::is_empty),
            "{entries:?}"
        );
        assert!(
            tx.attempt(|tx| tx.links("stock.transfer", transfer, "value_ids"))
                .is_err()
        );
        Ok(())
    })?;
    db.run(&Ctx::system(), |tx| {
        let row = tx.links("stock.transfer", transfer, "value_ids")?[0];
        assert!(tx.link(value::MODEL, row, "entry_id")?.is_some());
        agrees(tx)
    })
}
