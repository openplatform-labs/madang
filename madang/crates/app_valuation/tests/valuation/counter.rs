//! A later module uses goods up and makes others of them. It names the account opposite the stock.

use crate::books::{BELOW, agrees, balance, open};
use crate::entries::travel;
use crate::shared::{MOVE, dec, product, refusal};
use app_stock::plan::{Plan, Want, create};
use app_stock::transfer::Kind;
use app_stock::{complete, location, returns, value};
use app_valuation::COUNTER;
use mbase::{Clock, DateTime, Dec, Res};
use mkernel::*;
use mui::Module;

const WORKSHOP: Module = Module {
    models: register,
    screens: mui::no_screens,
    admin: mui::no_screens,
};

fn register(b: &mut Builder) -> Res<()> {
    for model in [location::MODEL, value::MODEL] {
        b.extend(model)
            .change("kind", |kind| kind.add_options(&[("workshop", "작업장")]))
            .done()?;
    }
    b.seed(|tx| {
        let vals = vals! { "name" => "작업장", "kind" => "workshop", "company_id" => Value::Null };
        tx.seed("test.workshop", location::MODEL, vals)?;
        Ok(())
    });
    Ok(())
}

fn database() -> Res<Db> {
    let mut modules = BELOW.to_vec();
    modules.push(app_valuation::MODULE);
    modules.push(WORKSHOP);
    open(&modules)
}

fn account(tx: &mut Tx, code: &str) -> Res<i64> {
    let vals = vals! { "code" => code, "name" => "재공품", "type" => "current_asset" };
    tx.create("account.account", vals)
}

/// To the workshop, or from it for an amount.
fn work(
    tx: &mut Tx,
    goods: i64,
    quantity: &str,
    amount: Option<Dec>,
    account: Option<i64>,
) -> Res<i64> {
    let place = tx.xid("test.workshop")?;
    let (kind, end) = match amount {
        Some(_) => (Kind::In, "source_id"),
        None => (Kind::Out, "target_id"),
    };
    let mut set = Vals::new();
    if let Some(account) = account {
        set.put(COUNTER, account);
    }
    if let Some(amount) = amount {
        value::give(&mut set, amount);
    }
    let plan = Plan {
        kind,
        warehouse: tx.find("stock.warehouse", Domain::All)?.unwrap(),
        partner: None,
        date: tx.today(),
        origin: "W-1".to_string(),
        set: vals! { end => place },
        wants: vec![Want {
            product: goods,
            quantity: dec(quantity),
            unit: tx.link("product.product", goods, "unit_id")?.unwrap(),
            set,
        }],
    };
    let transfer = create(tx, &plan)?.unwrap();
    let today = tx.today();
    complete::complete(tx, transfer, today)?;
    Ok(transfer)
}

fn used(tx: &mut Tx, transfer: i64) -> Res<Dec> {
    let entries = tx.links("stock.transfer", transfer, "value_ids")?;
    tx.sum(value::MODEL, &entries, "amount")?.neg()
}

fn back(tx: &mut Tx, transfer: i64, quantity: &str) -> Res<()> {
    let own = tx.links("stock.transfer", transfer, "move_ids")?[0];
    let back = returns::create(tx, transfer, &[(own, dec(quantity))])?;
    let today = tx.today();
    complete::complete(tx, back, today)
}

#[test]
fn what_is_used_up_becomes_what_is_made() -> Res<()> {
    let mut db = database()?;
    let (rubber, mat, went, came) = db.run(&Ctx::system(), |tx| {
        let (rubber, mat) = (product(tx, "고무", "0")?, product(tx, "매트", "0")?);
        let own = account(tx, "1290")?;
        travel(tx, Kind::In, rubber, "3", "33.333333")?;
        let went = work(tx, rubber, "2", None, Some(own))?;
        let cost = used(tx, went)?;
        assert_eq!(cost, dec("67"));
        let came = work(tx, mat, "7", Some(cost), Some(own))?;
        Ok((rubber, mat, went, came))
    })?;
    db.run(&Ctx::system(), agrees)?;
    db.run(&Ctx::system(), |tx| {
        assert_eq!(balance(tx, "1290")?, Dec::ZERO);
        assert_eq!(balance(tx, "1210")?, dec("100"));
        assert_eq!(balance(tx, "5010")?, Dec::ZERO);
        let company = tx.xid("base.company")?;
        assert_eq!(value::stock_of(tx, rubber, company)?.value, dec("33"));
        assert_eq!(value::stock_of(tx, mat, company)?.value, dec("67"));
        for (transfer, words) in [
            (went, "작업장 출고: 고무 2 개"),
            (came, "작업장 입고: 매트 7 개"),
        ] {
            let row = tx.links("stock.transfer", transfer, "value_ids")?[0];
            let entry = tx.link(value::MODEL, row, "entry_id")?.unwrap();
            let line = tx.links(MOVE, entry, "line_ids")?[0];
            assert_eq!(tx.text("account.move.line", line, "name")?, words);
        }
        Ok(())
    })?;
    // Undone, both ways use the same account again.
    db.run(&Ctx::system(), |tx| {
        back(tx, came, "7")?;
        back(tx, went, "2")
    })?;
    db.run(&Ctx::system(), agrees)?;
    db.run(&Ctx::system(), |tx| {
        assert_eq!(balance(tx, "1290")?, Dec::ZERO);
        assert_eq!(balance(tx, "5010")?, Dec::ZERO);
        let company = tx.xid("base.company")?;
        assert_eq!(value::stock_of(tx, rubber, company)?.value, dec("100"));
        Ok(())
    })?;
    db.audit()
}

/// Otherwise it would silently become the cost of something sold.
#[test]
fn a_new_kind_of_place_needs_an_account() -> Res<()> {
    let mut db = database()?;
    let (rubber, stock) = db.run(&Ctx::system(), |tx| {
        let rubber = product(tx, "고무", "0")?;
        travel(tx, Kind::In, rubber, "3", "100")?;
        let stock = tx.find("account.account", field("code").eq("1210"))?;
        Ok((rubber, stock))
    })?;
    let before = db.run(&Ctx::system(), |tx| tx.dump())?;
    let words = refusal(db.run(&Ctx::system(), |tx| work(tx, rubber, "1", None, None)));
    assert!(words.contains("상대 계정이 없어"), "{words}");
    let words = refusal(db.run(&Ctx::system(), |tx| work(tx, rubber, "1", None, stock)));
    assert!(words.contains("재고 계정이라서"), "{words}");
    assert_eq!(db.run(&Ctx::system(), |tx| tx.dump())?, before);
    db.audit()
}

/// The books are switched on after goods went to the workshop. Nobody could have given an account.
#[test]
fn what_happened_before_the_books_still_opens() -> Res<()> {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("workshop");
    if folder.exists() {
        std::fs::remove_dir_all(&folder)?;
    }
    std::fs::create_dir_all(&folder)?;
    let start = |modules: &[Module]| -> Res<Db> {
        let mut builder = Builder::new();
        for known in modules {
            (known.models)(&mut builder)?;
        }
        let clock = Clock::fixed(DateTime::from_secs(1_798_070_400)?);
        Db::open(&folder, builder.build()?, clock)
    };
    let mut modules = BELOW.to_vec();
    modules.push(WORKSHOP);
    {
        let mut db = start(&modules)?;
        db.run(&Ctx::system(), |tx| {
            let (rubber, mat) = (product(tx, "고무", "0")?, product(tx, "매트", "0")?);
            travel(tx, Kind::In, rubber, "3", "100")?;
            let went = work(tx, rubber, "2", None, None)?;
            let cost = used(tx, went)?;
            work(tx, mat, "1", Some(cost), None)
        })?;
    }
    modules.insert(3, app_valuation::MODULE);
    let mut db = start(&modules)?;
    db.run(&Ctx::system(), agrees)?;
    db.run(&Ctx::system(), |tx| {
        assert_eq!(balance(tx, "1210")?, dec("300"));
        assert_eq!(balance(tx, "5010")?, Dec::ZERO);
        Ok(())
    })?;
    db.audit()
}
