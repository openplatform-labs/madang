use crate::setup::{dec, empty, line, product, received, step, stock, user};
use app_stock::transfer::Kind;
use app_stock::{MANAGER, USER, count, plan, quant, reorder, value, warehouse};
use mbase::{Error, Res};
use mkernel::*;

fn denied<T: std::fmt::Debug>(result: Res<T>) -> bool {
    matches!(result, Err(Error::Access(_)))
}

#[test]
fn the_people_in_the_warehouse_do_their_work_and_no_more() -> Res<()> {
    let mut db = empty()?;
    let (keeper, clerk, paper) = step(&mut db, |tx| {
        let paper = product(tx, "종이", "100")?;
        received(tx, &[(paper, "9", "100")])?;
        Ok((
            user(tx, "keeper", &[USER])?,
            user(tx, "clerk", &["base.user"])?,
            paper,
        ))
    })?;
    let keeper = Ctx::user(keeper);
    let sale = db.run(&keeper, |tx| {
        let move_ids = vec![Cmd::Create(
            vals! { "product_id" => paper, "quantity" => 4 },
        )];
        let vals = vals! { "kind" => "out", "move_ids" => move_ids };
        let sale = tx.create("stock.transfer", vals)?;
        for action in ["confirm", "complete"] {
            tx.run_action("stock.transfer", action, &[sale], &Vals::new())?;
        }
        assert_eq!(tx.text("stock.transfer", sale, "state")?, "done");
        Ok(sale)
    })?;
    // What it cost is not theirs to know, and what is done not theirs to change.
    let own = step(&mut db, |tx| line(tx, sale))?;
    assert!(denied(db.run(&keeper, |tx| tx.dec(
        "stock.move",
        own,
        "unit_cost"
    ))));
    assert!(denied(
        db.run(&keeper, |tx| tx.search(value::MODEL, Domain::All))
    ));
    assert!(
        db.run(&keeper, |tx| tx.set(
            "stock.transfer",
            sale,
            "note",
            "나중에"
        ))
        .is_err()
    );
    let quant = step(&mut db, |tx| tx.find(quant::MODEL, Domain::All))?.unwrap_or(0);
    assert!(denied(db.run(&keeper, |tx| tx.set(
        quant::MODEL,
        quant,
        "quantity",
        90
    ))));
    let place = step(&mut db, stock)?;
    let count = db.run(&keeper, |tx| {
        let vals = vals! { "product_id" => paper, "location_id" => place, "counted" => 4 };
        tx.create(count::MODEL, vals)
    })?;
    let post = |tx: &mut Tx| tx.run_action(count::MODEL, "post", &[count], &Vals::new());
    assert!(db.run(&keeper, post).is_err());
    let own = step(&mut db, crate::setup::warehouse)?;
    let rule = vals! { "product_id" => paper, "warehouse_id" => own, "min" => 1, "max" => 2 };
    assert!(denied(
        db.run(&keeper, |tx| tx.create(reorder::MODEL, rule))
    ));
    // Who doesn't work in the warehouse sees how much there is of a product, but not what happens there.
    let clerk = Ctx::user(clerk);
    assert!(denied(
        db.run(&clerk, |tx| tx.search("stock.transfer", Domain::All))
    ));
    let on_hand = db.run(&clerk, |tx| tx.dec("product.product", paper, "on_hand"))?;
    assert_eq!(on_hand, dec("5")?);
    db.audit()
}

#[test]
fn a_document_plans_without_rights_in_the_warehouse() -> Res<()> {
    let mut db = empty()?;
    let (seller, plan) = step(&mut db, |tx| {
        let paper = product(tx, "종이", "100")?;
        received(tx, &[(paper, "9", "100")])?;
        let plan = crate::setup::plan_of(tx, Kind::Out, &[(paper, "4")])?;
        Ok((user(tx, "seller", &["base.user"])?, plan))
    })?;
    let transfer = db.run(&Ctx::user(seller), |tx| plan::create(tx, &plan))?;
    step(&mut db, |tx| {
        let state = tx.text("stock.transfer", transfer.unwrap_or(0), "state")?;
        assert_eq!(state, "ready");
        Ok(())
    })
}

#[test]
fn a_manager_does_the_rest() -> Res<()> {
    let mut db = empty()?;
    let (manager, paper, place) = step(&mut db, |tx| {
        let paper = product(tx, "종이", "100")?;
        received(tx, &[(paper, "9", "100")])?;
        Ok((user(tx, "manager", &[MANAGER])?, paper, stock(tx)?))
    })?;
    db.run(&Ctx::user(manager), |tx| {
        let vals = vals! { "product_id" => paper, "location_id" => place, "counted" => 4 };
        let count = tx.create(count::MODEL, vals)?;
        tx.run_action(count::MODEL, "post", &[count], &Vals::new())?;
        let answers = vals! { "cost" => 90, "note" => "시세" };
        tx.run_action("product.product", "revalue", &[paper], &answers)?;
        assert_eq!(
            tx.dec("product.product", paper, "stock_value")?,
            dec("360")?
        );
        let own = warehouse::default_warehouse(tx)?;
        let rule = vals! { "product_id" => paper, "warehouse_id" => own, "min" => 5, "max" => 9 };
        tx.create(reorder::MODEL, rule)?;
        let needs = reorder::needs(tx, None)?;
        assert_eq!(needs.first().map(|need| need.quantity), Some(dec("5")?));
        Ok(())
    })?;
    db.audit()
}

#[test]
fn companies_keep_their_goods_apart() -> Res<()> {
    let mut db = empty()?;
    let (paper, sister, other) = step(&mut db, |tx| {
        let paper = product(tx, "종이", "100")?;
        received(tx, &[(paper, "9", "100")])?;
        let sister = tx.create("res.company", vals! { "name" => "자매상사" })?;
        // Every company gets a warehouse of its own.
        let other = warehouse::of_company(tx, sister)?;
        Ok((paper, sister, other))
    })?;
    step(&mut db, |tx| {
        let mut plan = crate::setup::plan_of(tx, Kind::In, &[(paper, "2")])?;
        plan.warehouse = other;
        plan.wants[0].set.put("unit_cost", 300);
        let arrival = plan::create(tx, &plan)?.unwrap_or(0);
        assert_eq!(
            tx.link("stock.transfer", arrival, "company_id")?,
            Some(sister)
        );
        let today = tx.today();
        app_stock::complete::complete(tx, arrival, today)?;
        let first = tx.xid("base.company")?;
        for (company, quantity, value) in [(first, "9", "900"), (sister, "2", "600")] {
            let stock = value::stock_of(tx, paper, company)?;
            assert_eq!((stock.quantity, stock.value), (dec(quantity)?, dec(value)?));
            tx.in_company(Some(company), |tx| {
                assert_eq!(tx.dec("product.product", paper, "on_hand")?, dec(quantity)?);
                assert_eq!(value::value_at(tx, today)?, dec(value)?);
                Ok(())
            })?;
        }
        Ok(())
    })?;
    // A person of the first company knows nothing of the other's stock.
    let keeper = step(&mut db, |tx| user(tx, "keeper", &[USER]))?;
    db.run(&Ctx::user(keeper), |tx| {
        assert_eq!(tx.count(quant::MODEL, Domain::All)?, 1);
        assert_eq!(tx.count("stock.transfer", Domain::All)?, 1);
        Ok(())
    })?;
    let mixed = db.run(&Ctx::system(), |tx| {
        let target = stock(tx)?;
        let vals = vals! { "kind" => "in", "warehouse_id" => other, "target_id" => target };
        tx.create("stock.transfer", vals)
    });
    assert!(matches!(mixed, Err(Error::Invalid(text)) if text.contains("회사")));
    db.audit()
}
