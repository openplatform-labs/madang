//! Goods from a kind of place that a later module adds, for an amount that this module gives.

use crate::setup::{
    dec, line, plan_of, planned, product, received, refused, step, user, warehouse, with,
};
use app_stock::complete::{self, Entry, Rest};
use app_stock::transfer::Kind;
use app_stock::{location, plan, returns, value};
use mbase::{Dec, Error, Res};
use mkernel::*;

const KIND: (&str, &str) = ("workshop", "작업장");

fn module(b: &mut Builder) -> Res<()> {
    for model in [location::MODEL, value::MODEL] {
        b.extend(model)
            .change("kind", |kind| kind.add_options(&[KIND]))
            .done()?;
    }
    b.seed(|tx| {
        let vals = vals! { "name" => "작업장", "kind" => "workshop", "company_id" => Value::Null };
        tx.seed("test.workshop", location::MODEL, vals)?;
        Ok(())
    });
    Ok(())
}

/// Plans what comes from the workshop, for this amount in all.
fn coming(tx: &mut Tx, goods: i64, quantity: &str, amount: &str) -> Res<i64> {
    let mut plan = plan_of(tx, Kind::In, &[(goods, quantity)])?;
    plan.set.put("source_id", tx.xid("test.workshop")?);
    for want in &mut plan.wants {
        value::give(&mut want.set, dec(amount)?);
    }
    plan::create(tx, &plan)?.ok_or_else(|| Error::Bug("nothing planned".to_string()))
}

fn made(tx: &mut Tx, goods: i64, quantity: &str, amount: &str) -> Res<i64> {
    let transfer = coming(tx, goods, quantity, amount)?;
    let today = tx.today();
    complete::complete(tx, transfer, today)?;
    Ok(transfer)
}

fn stock(tx: &mut Tx, goods: i64) -> Res<[String; 2]> {
    let company = tx.xid("base.company")?;
    let stock = value::stock_of(tx, goods, company)?;
    Ok([stock.quantity, stock.value].map(|it| it.to_string()))
}

fn amount(tx: &mut Tx, transfer: i64) -> Res<Dec> {
    let entries = tx.links("stock.transfer", transfer, "value_ids")?;
    tx.sum(value::MODEL, &entries, "amount")
}

#[test]
fn the_amount_is_kept_to_the_last_won() -> Res<()> {
    let mut db = with(module)?;
    let mat = step(&mut db, |tx| product(tx, "매트", "5000"))?;
    // 100 for three has no cost for one that would give it back.
    let first = step(&mut db, |tx| made(tx, mat, "3", "100"))?;
    step(&mut db, |tx| {
        assert_eq!(stock(tx, mat)?, ["3", "100"]);
        let entry = tx.links("stock.transfer", first, "value_ids")?;
        assert_eq!(tx.text(value::MODEL, entry[0], "kind")?, "workshop");
        Ok(())
    })?;
    // Nothing is an amount too.
    step(&mut db, |tx| made(tx, mat, "1", "0"))?;
    step(&mut db, |tx| {
        assert_eq!(stock(tx, mat)?, ["4", "100"]);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn what_goes_back_takes_its_part() -> Res<()> {
    let mut db = with(module)?;
    let mat = step(&mut db, |tx| product(tx, "매트", "0"))?;
    let first = step(&mut db, |tx| made(tx, mat, "3", "100"))?;
    step(&mut db, |tx| received(tx, &[(mat, "3", "900")]))?;
    let mut sum = Dec::ZERO;
    for _ in 0..3 {
        let back = step(&mut db, |tx| {
            let own = line(tx, first)?;
            let back = returns::create(tx, first, &[(own, Dec::ONE)])?;
            let copied = line(tx, back)?;
            assert!(!tx.flag("stock.move", copied, "is_amount_given")?);
            let today = tx.today();
            complete::complete(tx, back, today)?;
            Ok(back)
        })?;
        sum = step(&mut db, |tx| sum.add(amount(tx, back)?))?;
    }
    assert_eq!(sum, dec("-100")?);
    db.audit()
}

#[test]
fn an_amount_is_for_the_whole_line() -> Res<()> {
    let mut db = with(module)?;
    let mat = step(&mut db, |tx| product(tx, "매트", "0"))?;
    let transfer = step(&mut db, |tx| coming(tx, mat, "3", "100"))?;
    for quantity in ["2", "4"] {
        for rest in [Rest::Later, Rest::Drop] {
            let words = refused(&mut db, |tx| {
                let entry = Entry {
                    move_id: line(tx, transfer)?,
                    quantity: dec(quantity)?,
                    lots: Vec::new(),
                };
                let today = tx.today();
                complete::complete_with(tx, transfer, &[entry], rest, today)
            })?;
            assert_eq!(
                words,
                "금액이 정해진 품목은 계획한 수량 그대로 완료해야 합니다."
            );
        }
    }
    for wrong in ["-1", "0.5"] {
        let words = refused(&mut db, |tx| made(tx, mat, "3", wrong))?;
        assert!(words.contains("회사 통화의 단위"), "{wrong}: {words}");
    }
    db.audit()
}

/// It would get lost, and with it what was used up.
#[test]
fn an_amount_that_has_no_place_is_refused() -> Res<()> {
    let mut db = with(module)?;
    let (mat, tape) = step(&mut db, |tx| {
        let mat = product(tx, "매트", "10")?;
        let vals = vals! { "name" => "끈", "is_stocked" => false };
        let tape = tx.create("product.product", vals)?;
        received(tx, &[(mat, "5", "10")])?;
        Ok((mat, tape))
    })?;
    let words = refused(&mut db, |tx| made(tx, tape, "1", "10"))?;
    assert!(words.contains("재고로 들어오는 품목에만"), "{words}");
    let words = refused(&mut db, |tx| {
        let mut plan = plan_of(tx, Kind::Out, &[(mat, "1")])?;
        value::give(&mut plan.wants[0].set, Dec::ONE);
        let transfer = plan::create(tx, &plan)?.unwrap_or(0);
        let today = tx.today();
        complete::complete(tx, transfer, today)
    })?;
    assert!(words.contains("재고로 들어오는 품목에만"), "{words}");
    db.audit()
}

/// What goes out to the workshop costs what it costs on average, and nobody in the warehouse can set an amount.
#[test]
fn only_the_program_gives_amounts() -> Res<()> {
    let mut db = with(module)?;
    let (mat, clerk) = step(&mut db, |tx| {
        let mat = product(tx, "매트", "0")?;
        received(tx, &[(mat, "4", "25")])?;
        let clerk = user(tx, "clerk", &["stock.manager"])?;
        Ok((mat, clerk))
    })?;
    let draft = step(&mut db, |tx| {
        let mut plan = plan_of(tx, Kind::Out, &[(mat, "1")])?;
        plan.set.put("target_id", tx.xid("test.workshop")?);
        let used = plan::create(tx, &plan)?.unwrap_or(0);
        let today = tx.today();
        complete::complete(tx, used, today)?;
        assert_eq!(amount(tx, used)?, dec("-25")?);
        planned(tx, Kind::In, &[(mat, "1")])
    })?;
    let own = warehouse_of(&mut db)?;
    let result = db.run(&Ctx::user(clerk), |tx| {
        let line = vals! { "product_id" => mat, "is_amount_given" => true, "given_amount" => 5 };
        let vals =
            vals! { "kind" => "in", "warehouse_id" => own, "move_ids" => vec![Cmd::Create(line)] };
        tx.save("stock.transfer", None, 0, vals)
    });
    assert!(format!("{result:?}").contains("정"), "{result:?}");
    let line = step(&mut db, |tx| line(tx, draft))?;
    let result = db.run(&Ctx::user(clerk), |tx| {
        tx.save("stock.move", Some(line), 0, vals! { "given_amount" => 5 })
    });
    assert!(format!("{result:?}").contains("정"), "{result:?}");
    db.audit()
}

fn warehouse_of(db: &mut Db) -> Res<i64> {
    db.run(&Ctx::system(), warehouse)
}
