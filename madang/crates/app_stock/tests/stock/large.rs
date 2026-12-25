//! No count, plan or value is so large that the stock of others can't be added up any more.

use crate::setup::*;
use app_stock::transfer::Kind;
use app_stock::{complete, count, moves, returns, value};
use mbase::Res;
use mkernel::*;

const TRILLION: &str = "1000000000000";

fn counted(tx: &mut Tx, product: i64, quantity: &str) -> Res<i64> {
    let vals = vals! { "product_id" => product, "location_id" => stock(tx)? };
    let id = tx.create(count::MODEL, vals)?;
    count::enter(tx, id, dec(quantity)?)?;
    Ok(id)
}

#[test]
fn a_count_and_a_plan_stay_below_a_trillion() -> Res<()> {
    let mut db = empty()?;
    let sand = step(&mut db, |tx| product(tx, "모래", "0"))?;
    for quantity in [TRILLION, "800000000000000"] {
        let words = refused(&mut db, |tx| counted(tx, sand, quantity))?;
        assert!(
            words.contains("'실제 수량'") && words.contains("너무 큽니다"),
            "{words}"
        );
        let words = refused(&mut db, |tx| planned(tx, Kind::In, &[(sand, quantity)]))?;
        assert!(
            words.contains("'수량'") && words.contains("너무 큽니다"),
            "{words}"
        );
        let words = refused(&mut db, |tx| {
            let vals = vals! { "product_id" => sand, "max" => dec(quantity)? };
            tx.create(app_stock::reorder::MODEL, vals)
        })?;
        assert!(
            words.contains("'최대'") && words.contains("너무 큽니다"),
            "{words}"
        );
    }
    db.audit()
}

/// Neither the quantity nor the cost is too large by itself.
#[test]
fn a_change_of_the_stock_is_worth_less_than_a_trillion() -> Res<()> {
    let mut db = empty()?;
    let (gold, sand) = step(&mut db, |tx| {
        let gold = product(tx, "금괴", "1000000")?;
        let sand = product(tx, "모래", "1")?;
        received(tx, &[(sand, "1000000", "1")])?;
        Ok((gold, sand))
    })?;
    let words = refused(&mut db, |tx| {
        let id = counted(tx, gold, "1000000")?;
        let today = tx.today();
        count::post(tx, id, today)
    })?;
    assert!(words.contains("금액이 너무 큽니다"), "{words}");
    let words = refused(&mut db, |tx| {
        let today = tx.today();
        value::revalue(tx, sand, dec("1000001")?, today, "")
    })?;
    assert!(words.contains("금액이 너무 큽니다"), "{words}");
    db.audit()
}

/// Nobody has typed what a return is worth, and it is from an entry that is there already.
#[test]
fn goods_can_always_go_back() -> Res<()> {
    let mut db = empty()?;
    let (receipt, sand) = step(&mut db, |tx| {
        let sand = product(tx, "모래", "1")?;
        Ok((received(tx, &[(sand, "1000", "1")])?, sand))
    })?;
    // In steps that are small enough, one of them comes to be worth more than a billion.
    for cost in ["900000000", "1700000000"] {
        step(&mut db, |tx| {
            let today = tx.today();
            value::revalue(tx, sand, dec(cost)?, today, "")
        })?;
    }
    step(&mut db, |tx| {
        let first = line(tx, receipt)?;
        let back = returns::create(tx, receipt, &[(first, dec("1000")?)])?;
        // What an old receipt has cost for one of them.
        let own = line(tx, back)?;
        tx.set(moves::MODEL, own, "unit_cost", dec(TRILLION)?)?;
        let today = tx.today();
        complete::complete(tx, back, today)?;
        let company = tx.company().unwrap();
        assert!(value::stock_of(tx, sand, company)?.value.is_zero());
        Ok(())
    })?;
    let words = refused(&mut db, |tx| {
        let first = line(tx, receipt)?;
        tx.set(moves::MODEL, first, "unit_cost", dec(TRILLION)?)
    })?;
    assert!(words.contains("'원가'"), "{words}");
    db.audit()
}
