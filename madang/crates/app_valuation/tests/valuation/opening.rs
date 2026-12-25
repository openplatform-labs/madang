//! A company that has worked with the warehouse for years switches the books on.

use crate::books::{BELOW, agrees, balance, clears};
use crate::shared::*;
use app_purchase::bill::{What, create};
use app_stock::plan::{Plan, Want, create as plan};
use app_stock::transfer::Kind;
use app_stock::{complete, value};
use mbase::{Clock, DateTime, Res};
use mkernel::*;
use mui::Module;

fn registry(modules: &[Module]) -> Res<Registry> {
    let mut builder = Builder::new();
    for known in modules {
        (known.models)(&mut builder)?;
    }
    builder.build()
}

fn sold(tx: &mut Tx, product: i64, quantity: &str, date: &str) -> Res<()> {
    let want = Want {
        product,
        quantity: dec(quantity),
        unit: tx.link("product.product", product, "unit_id")?.unwrap(),
        set: Vals::new(),
    };
    let wanted = Plan {
        kind: Kind::Out,
        warehouse: tx.find("stock.warehouse", Domain::All)?.unwrap(),
        partner: None,
        date: day(date),
        origin: String::new(),
        set: Vals::new(),
        wants: vec![want],
    };
    let transfer = plan(tx, &wanted)?.unwrap();
    complete::complete(tx, transfer, day(date))?;
    Ok(())
}

#[test]
fn everything_so_far_becomes_one_entry() -> Res<()> {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let path = folder.join("opening");
    if path.exists() {
        std::fs::remove_dir_all(&path)?;
    }
    std::fs::create_dir_all(&path)?;
    let clock = || Ok::<Clock, mbase::Error>(Clock::fixed(DateTime::from_secs(1_798_070_400)?));
    let mut modules = BELOW.to_vec();
    modules.push(app_purchase::MODULE);
    {
        let mut db = Db::open(&path, registry(&modules)?, clock()?)?;
        db.run(&Ctx::system(), |tx| {
            let shop = vendor(tx, "가온지업")?;
            let paper = product(tx, "도화지", "90")?;
            let order = ordered(tx, shop, &[(paper, "20", "100")])?;
            receive(tx, order, &["20"])?;
            // One before the new year, one after it. Half of what came is billed.
            sold(tx, paper, "3", "2025-11-03")?;
            sold(tx, paper, "2", "2026-02-10")?;
            let made = create(tx, &[order], What::Owed, Some(tx.today()), "")?[0];
            let item = tx.links(MOVE, made, "item_ids")?[0];
            tx.set(ITEM, item, "quantity", 10)?;
            app_account::entry::post(tx, &[made])?;
            assert_eq!(balance(tx, "2090")?, dec("1000"));
            Ok(())
        })?;
    }
    modules.push(app_valuation::MODULE);
    for _ in 0..2 {
        // The second start finds nothing more to do.
        let mut db = Db::open(&path, registry(&modules)?, clock()?)?;
        db.run(&Ctx::system(), clears)?;
        db.run(&Ctx::system(), |tx| {
            assert_eq!(tx.count(MOVE, field(app_valuation::OWN).eq(true))?, 1);
            assert_eq!(balance(tx, "1210")?, dec("1500"));
            assert_eq!(balance(tx, "2090")?, dec("-1000"));
            assert_eq!(balance(tx, "5010")?, dec("200"));
            assert_eq!(balance(tx, "3510")?, dec("300"));
            let open = field("entry_id").is_empty();
            assert_eq!(tx.count(value::MODEL, open)?, 0);
            Ok(())
        })?;
        db.audit()?;
    }
    // From then on, every change has its own entry.
    let mut db = Db::open(&path, registry(&modules)?, clock()?)?;
    db.run(&Ctx::system(), |tx| {
        let paper = tx.find("product.product", field("name").eq("도화지"))?;
        sold(tx, paper.unwrap(), "1", "2026-12-24")?;
        assert_eq!(tx.count(MOVE, field(app_valuation::OWN).eq(true))?, 2);
        agrees(tx)
    })?;
    db.audit()
}

/// Nobody has typed the sum of all that a company has, and the server has to start.
#[test]
fn a_company_with_goods_for_trillions_can_start() -> Res<()> {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let path = folder.join("opening-large");
    if path.exists() {
        std::fs::remove_dir_all(&path)?;
    }
    std::fs::create_dir_all(&path)?;
    let clock = || Ok::<Clock, mbase::Error>(Clock::fixed(DateTime::from_secs(1_798_070_400)?));
    let mut modules = BELOW.to_vec();
    modules.push(app_purchase::MODULE);
    {
        let mut db = Db::open(&path, registry(&modules)?, clock()?)?;
        db.run(&Ctx::system(), |tx| {
            let shop = vendor(tx, "가온지업")?;
            for name in ["금괴", "은괴"] {
                let bars = product(tx, name, "90")?;
                for _ in 0..2 {
                    let order = ordered(tx, shop, &[(bars, "8", "100000000000")])?;
                    receive(tx, order, &["8"])?;
                }
            }
            Ok(())
        })?;
    }
    modules.push(app_valuation::MODULE);
    let mut db = Db::open(&path, registry(&modules)?, clock()?)?;
    db.run(&Ctx::system(), |tx| {
        assert_eq!(balance(tx, "1210")?, dec("3200000000000"));
        // The category gets another account.
        let bars = tx.find("product.product", Domain::All)?.unwrap();
        let category = tx.link("product.product", bars, "category_id")?.unwrap();
        let other = field("type").eq("inventory").and(field("code").ne("1210"));
        let other = tx.find("account.account", other)?;
        assert!(other.is_some());
        tx.set("product.category", category, "stock_id", other)
    })?;
    db.run(&Ctx::system(), agrees)?;
    db.audit()
}
