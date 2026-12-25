//! Who gets the goods when there are too few of them.

use crate::setup::{dec, empty, line, plan_of, product, received, refused, state, step};
use app_stock::complete::{self, Entry, Rest};
use app_stock::transfer::Kind;
use app_stock::{plan, steps};
use mbase::Res;
use mkernel::*;

/// Wants ten in so many days.
fn sale(tx: &mut Tx, product: i64, days: i32) -> Res<i64> {
    let mut plan = plan_of(tx, Kind::Out, &[(product, "10")])?;
    plan.date = tx.today().add_days(days)?;
    Ok(plan::create(tx, &plan)?.unwrap_or(0))
}

#[test]
fn who_needs_them_first_gets_them_first() -> Res<()> {
    let mut db = empty()?;
    let paper = step(&mut db, |tx| product(tx, "종이", "100"))?;
    let later = step(&mut db, |tx| sale(tx, paper, 5))?;
    let sooner = step(&mut db, |tx| sale(tx, paper, 1))?;
    step(&mut db, |tx| received(tx, &[(paper, "14", "100")]))?;
    let states = |tx: &mut Tx| -> Res<[String; 2]> { Ok([state(tx, sooner)?, state(tx, later)?]) };
    step(&mut db, |tx| {
        assert_eq!(states(tx)?, ["ready", "partial"]);
        steps::cancel(tx, sooner)?;
        assert_eq!(states(tx)?, ["cancelled", "ready"]);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_transfer_takes_what_others_have_set_aside() -> Res<()> {
    let mut db = empty()?;
    let paper = step(&mut db, |tx| {
        let paper = product(tx, "종이", "100")?;
        received(tx, &[(paper, "12", "100")])?;
        Ok(paper)
    })?;
    let first = step(&mut db, |tx| sale(tx, paper, 1))?;
    let second = step(&mut db, |tx| sale(tx, paper, 2))?;
    let claim =
        |tx: &mut Tx, id: i64| tx.run_action("stock.transfer", "claim", &[id], &Vals::new());
    step(&mut db, |tx| {
        claim(tx, second)?;
        assert_eq!(state(tx, second)?, "ready");
        assert_eq!(state(tx, first)?, "partial");
        // The other way round just as well.
        claim(tx, first)?;
        assert_eq!(state(tx, first)?, "ready");
        assert_eq!(state(tx, second)?, "partial");
        Ok(())
    })?;
    // What the hand holds can go, whoever it was meant for.
    step(&mut db, |tx| {
        let entry = Entry {
            move_id: line(tx, second)?,
            quantity: dec("10")?,
            lots: Vec::new(),
        };
        let today = tx.today();
        let rest = complete::complete_with(tx, second, &[entry], Rest::Later, today)?;
        assert_eq!(rest, None);
        assert_eq!(state(tx, first)?, "partial");
        let own = line(tx, first)?;
        assert_eq!(tx.dec("stock.move", own, "reserved")?, dec("2")?);
        Ok(())
    })?;
    assert!(refused(&mut db, |tx| claim(tx, first))?.contains("입고를 기다려야"));
    db.audit()
}

#[test]
fn what_is_not_wanted_any_more_is_dropped() -> Res<()> {
    let mut db = empty()?;
    let (paper, pen) = step(&mut db, |tx| {
        let goods = (product(tx, "종이", "100")?, product(tx, "펜", "10")?);
        received(tx, &[(goods.0, "12", "100"), (goods.1, "5", "10")])?;
        Ok(goods)
    })?;
    step(&mut db, |tx| {
        let plan = plan_of(tx, Kind::Out, &[(paper, "10"), (pen, "5")])?;
        let sale = plan::create(tx, &plan)?.unwrap_or(0);
        let entry = Entry {
            move_id: line(tx, sale)?,
            quantity: dec("7")?,
            lots: Vec::new(),
        };
        let today = tx.today();
        assert_eq!(
            complete::complete_with(tx, sale, &[entry], Rest::Drop, today)?,
            None
        );
        assert_eq!(state(tx, sale)?, "done");
        let mut states = Vec::new();
        for id in tx.links("stock.transfer", sale, "move_ids")? {
            states.push(tx.text("stock.move", id, "state")?);
        }
        assert_eq!(states, ["done", "cancelled"]);
        // More than planned is fine too, if it is there.
        let more = sale_of(tx, pen)?;
        assert_eq!(tx.dec("stock.move", more, "done")?, dec("5")?);
        Ok(())
    })?;
    db.audit()
}

/// Two were ordered and five go.
fn sale_of(tx: &mut Tx, product: i64) -> Res<i64> {
    let plan = plan_of(tx, Kind::Out, &[(product, "2")])?;
    let sale = plan::create(tx, &plan)?.unwrap_or(0);
    let own = line(tx, sale)?;
    let entry = Entry {
        move_id: own,
        quantity: dec("5")?,
        lots: Vec::new(),
    };
    let today = tx.today();
    complete::complete_with(tx, sale, &[entry], Rest::Later, today)?;
    Ok(own)
}
