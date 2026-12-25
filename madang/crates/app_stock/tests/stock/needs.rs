use crate::setup::{dec, empty, planned, product, received, refused, step, warehouse};
use app_stock::levels::{self, Levels};
use app_stock::reorder::{self, Need};
use app_stock::transfer::Kind;
use app_stock::{complete, steps};
use mbase::{Dec, Res};
use mkernel::*;

/// The needs of the first company, which the program doesn't work for by itself.
fn needs(tx: &mut Tx, warehouse: Option<i64>) -> Res<Vec<Need>> {
    let company = tx.xid("base.company")?;
    tx.in_company(Some(company), |tx| reorder::needs(tx, warehouse))
}

fn rule(tx: &mut Tx, product: i64, min: i64, max: i64, multiple: i64) -> Res<i64> {
    let vals = vals! {
        "product_id" => product,
        "warehouse_id" => warehouse(tx)?,
        "min" => min,
        "max" => max,
        "multiple" => multiple,
    };
    tx.create(reorder::MODEL, vals)
}

#[test]
fn a_rule_asks_for_what_the_forecast_lacks() -> Res<()> {
    let mut db = empty()?;
    let (paper, own) = step(&mut db, |tx| {
        let paper = product(tx, "종이", "100")?;
        rule(tx, paper, 20, 50, 12)?;
        Ok((paper, warehouse(tx)?))
    })?;
    let wanted = |tx: &mut Tx| -> Res<Vec<String>> {
        let all = needs(tx, Some(own))?;
        Ok(all.iter().map(|need| need.quantity.to_string()).collect())
    };
    // Fifty are five dozen, as four are not enough.
    step(&mut db, |tx| {
        assert_eq!(wanted(tx)?, ["60"]);
        received(tx, &[(paper, "25", "100")])?;
        assert_eq!(wanted(tx)?, [""; 0]);
        Ok(())
    })?;
    let sale = step(&mut db, |tx| planned(tx, Kind::Out, &[(paper, "8")]))?;
    step(&mut db, |tx| {
        // Seventeen will be left: 33 are missing.
        assert_eq!(wanted(tx)?, ["36"]);
        let more = planned(tx, Kind::In, &[(paper, "3")])?;
        assert_eq!(wanted(tx)?, [""; 0], "exactly the minimum is enough");
        steps::cancel(tx, more)?;
        assert_eq!(wanted(tx)?, ["36"]);
        // Somebody has written an order that isn't confirmed yet.
        let rule = tx.find(reorder::MODEL, Domain::All)?.unwrap_or(0);
        tx.set(reorder::MODEL, rule, "planned", 36)?;
        assert_eq!(wanted(tx)?, [""; 0]);
        tx.set(reorder::MODEL, rule, "planned", 0)?;
        steps::cancel(tx, sale)?;
        assert_eq!(wanted(tx)?, [""; 0]);
        assert_eq!(tx.dec(reorder::MODEL, rule, "forecast")?, dec("25")?);
        Ok(())
    })?;
    let words = refused(&mut db, |tx| {
        let pen = product(tx, "펜", "1")?;
        rule(tx, pen, 20, 10, 0)
    })?;
    assert_eq!(words, "'최대'는 최소보다 적을 수 없습니다.");
    assert!(refused(&mut db, |tx| rule(tx, paper, 1, 2, 0))?.contains("이미 있습니다"));
    db.audit()
}

#[test]
fn levels_of_each_warehouse_and_of_all() -> Res<()> {
    let mut db = empty()?;
    let (paper, first, second) = step(&mut db, |tx| {
        let vals = vals! { "name" => "남쪽 창고", "code" => "NM" };
        let company = tx.xid("base.company")?;
        let second = tx.create("stock.warehouse", vals.set("company_id", company))?;
        Ok((product(tx, "종이", "100")?, warehouse(tx)?, second))
    })?;
    step(&mut db, |tx| {
        received(tx, &[(paper, "10", "100")])?;
        planned(tx, Kind::In, &[(paper, "7")])?;
        planned(tx, Kind::Out, &[(paper, "4")])
    })?;
    // Three are on their way from one to the other: going here, coming there, and neither for the company.
    let between = step(&mut db, |tx| {
        let mut plan = crate::setup::plan_of(tx, Kind::Internal, &[(paper, "3")])?;
        let target = app_stock::warehouse::stock(tx, second)?;
        plan.set.put("target_id", target);
        app_stock::plan::create(tx, &plan)
    })?
    .unwrap_or(0);
    let number = |number: i64| Dec::from_int(number).unwrap_or(Dec::ZERO);
    let levels = |[on_hand, reserved, free, coming, going]: [i64; 5]| Levels {
        on_hand: number(on_hand),
        reserved: number(reserved),
        free: number(free),
        coming: number(coming),
        going: number(going),
    };
    step(&mut db, |tx| {
        let company = tx.xid("base.company")?;
        tx.in_company(Some(company), |tx| {
            assert_eq!(
                levels::of(tx, paper, Some(first))?,
                levels([10, 7, 3, 7, 7])
            );
            assert_eq!(
                levels::of(tx, paper, Some(second))?,
                levels([0, 0, 0, 3, 0])
            );
            assert_eq!(levels::of(tx, paper, None)?, levels([10, 7, 3, 7, 4]));
            assert_eq!(tx.dec("product.product", paper, "forecast")?, dec("13")?);
            let today = tx.today();
            complete::complete(tx, between, today)?;
            assert_eq!(
                levels::of(tx, paper, Some(second))?,
                levels([3, 0, 3, 0, 0])
            );
            assert_eq!(levels::of(tx, paper, None)?.on_hand, dec("10")?);
            Ok(())
        })
    })?;
    db.audit()
}

#[test]
fn every_product_has_an_entry() -> Res<()> {
    let mut db = empty()?;
    step(&mut db, |tx| {
        let paper = product(tx, "종이", "100")?;
        let all = levels::of_all(tx, &[paper], None)?;
        assert_eq!(all.get(&paper), Some(&Levels::default()));
        assert!(levels::of_all(tx, &[], None)?.is_empty());
        Ok(())
    })
}
