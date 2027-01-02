//! Amounts that an entry moves from one segment to another.

use crate::setup::*;
use app_account::entry;
use app_segment::shift::{MOVED, shift};

fn amount(tx: &mut Tx, name: &str, place: usize) -> Res<String> {
    let company = tx.xid("base.company")?;
    let table = table(tx, company)?;
    Ok(table
        .get(name)
        .map_or(Dec::ZERO, |row| row[place])
        .to_string())
}

fn sold(tx: &mut Tx, firm: &Firm) -> Res<i64> {
    sell(
        tx,
        vals! { "partner_id" => firm.customer },
        vals! {
            "product_id" => firm.work, "quantity" => 10, "unit_price" => 100, OF => firm.machines,
        },
    )
}

fn refund(tx: &mut Tx, made: i64, item: i64, quantity: &str) -> Res<()> {
    let row = vals! { "id" => item, "quantity" => dec(quantity) };
    let args = vals! { "date" => day(TODAY), "rows" => vec![Cmd::Create(row)] };
    tx.run_action(MOVE, "reverse", &[made], &args)?;
    Ok(())
}

#[test]
fn a_move_changes_the_segments_and_not_the_company() -> Res<()> {
    let (mut db, views) = db()?;
    let (firm, made) = step(&mut db, |tx| {
        let firm = firm(tx)?;
        let made = sold(tx, &firm)?;
        Ok((firm, made))
    })?;
    step(&mut db, |tx| {
        let item = counted(tx, made)?[0];
        refund(tx, made, item, "2")?;
        // The refund goes along.
        let entry = shift(tx, &[item], firm.parts, day(TODAY), "잘못 적음")?[0];
        assert_eq!(counted(tx, entry)?.len(), 4);
        assert_eq!(amount(tx, "설비사업부", 0)?, "0");
        assert_eq!(amount(tx, "부품사업부", 0)?, "800");
        // So does a later one.
        refund(tx, made, item, "3")?;
        assert_eq!(amount(tx, "설비사업부", 0)?, "0");
        assert_eq!(amount(tx, "부품사업부", 0)?, "500");
        agrees(tx, &views)?;
        assert!(tx.text(MOVE, entry, "note")?.contains("잘못 적음"));
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_move_goes_on_and_back() -> Res<()> {
    let (mut db, views) = db()?;
    let (firm, item, away, on) = step(&mut db, |tx| {
        let firm = firm(tx)?;
        let made = cost(tx, "6010", 700, None, TODAY)?;
        entry::post(tx, &[made])?;
        let item = counted(tx, made)?[0];
        assert_eq!(amount(tx, NOTHING, 2)?, "700");
        let away = shift(tx, &[item], firm.machines, day(TODAY), "빠진 부문")?[0];
        assert_eq!(amount(tx, NOTHING, 2)?, "0");
        let put = field("move_id").eq(away).and(field(OF).is_set());
        let put = tx.find(ITEM, put)?.unwrap();
        let on = shift(tx, &[put], firm.parts, day(TODAY), "다시")?[0];
        assert_eq!(amount(tx, "설비사업부", 2)?, "0");
        assert_eq!(amount(tx, "부품사업부", 2)?, "700");
        agrees(tx, &views)?;
        Ok((firm, item, away, on))
    })?;
    // It was moved already, and what was taken out is nobody's.
    let twice = step(&mut db, |tx| {
        shift(tx, &[item], firm.parts, day(TODAY), "또")
    });
    assert!(refusal(twice).contains("이미 다른 부문으로"));
    let out = step(&mut db, |tx| {
        let out = field("move_id").eq(away).and(field(OF).is_empty());
        let out = tx.find(ITEM, out.and(field(MOVED).is_set()))?.unwrap();
        shift(tx, &[out], firm.parts, day(TODAY), "또")
    });
    assert!(refusal(out).contains("뺀 금액"));
    for entry in [away, on] {
        let opened = step(&mut db, |tx| {
            tx.run_action(MOVE, "reset", &[entry], &Vals::new())
        });
        assert!(refusal(opened).contains("역분개"));
    }
    let opened = step(&mut db, |tx| {
        let made = tx.link(ITEM, item, "move_id")?.unwrap();
        tx.run_action(MOVE, "reset", &[made], &Vals::new())
    });
    assert!(refusal(opened).contains("옮긴 전표를 역분개"));
    step(&mut db, |tx| {
        tx.run_action(MOVE, "reverse", &[on], &vals! { "date" => day(TODAY) })?;
        assert_eq!(amount(tx, "설비사업부", 2)?, "700");
        tx.run_action(MOVE, "reverse", &[away], &vals! { "date" => day(TODAY) })?;
        assert_eq!(amount(tx, NOTHING, 2)?, "700");
        assert_eq!(amount(tx, "설비사업부", 2)?, "0");
        // Now it can be moved again.
        shift(tx, &[item], firm.common, day(TODAY), "공통")?;
        assert_eq!(amount(tx, "공통", 2)?, "700");
        agrees(tx, &views)?;
        Ok(())
    })?;
    db.audit()
}

#[test]
fn the_reversal_of_a_moved_line_takes_it_from_where_it_is() -> Res<()> {
    let (mut db, views) = db()?;
    step(&mut db, |tx| {
        let firm = firm(tx)?;
        let made = cost(tx, "6010", 700, Some(firm.parts), TODAY)?;
        entry::post(tx, &[made])?;
        let item = counted(tx, made)?[0];
        shift(tx, &[item], firm.machines, day(TODAY), "잘못 적음")?;
        tx.run_action(MOVE, "reverse", &[made], &vals! { "date" => day(TODAY) })?;
        for name in ["설비사업부", "부품사업부"] {
            assert_eq!(amount(tx, name, 2)?, "0", "{name}");
        }
        agrees(tx, &views)?;
        Ok(())
    })?;
    db.audit()
}

/// The cost of goods that come back goes where their cost is by then.
#[test]
fn what_comes_back_goes_where_its_cost_is() -> Res<()> {
    let (mut db, views) = db()?;
    step(&mut db, |tx| {
        let firm = firm(tx)?;
        let bought = ordered(tx, firm.shop, &[(firm.bolt, "10", "100")])?;
        receive(tx, bought, &["10"])?;
        let order = sale(
            tx,
            vals! { "partner_id" => firm.customer },
            vals! { "product_id" => firm.bolt, "quantity" => 5, "unit_price" => 300 },
        )?;
        deliver(tx, order)?;
        let went = field("sale_line_id.order_id").eq(order);
        let went = tx.find(STOCK_MOVE, went)?.unwrap();
        let change = tx.find("stock.value", field("move_id").eq(went))?.unwrap();
        let entry = tx.link("stock.value", change, "entry_id")?.unwrap();
        let cost = counted(tx, entry)?[0];
        shift(tx, &[cost], firm.machines, day(TODAY), "잘못 적음")?;
        let transfer = tx.link(STOCK_MOVE, went, "transfer_id")?.unwrap();
        let back = app_stock::returns::create(tx, transfer, &[(went, dec("2"))])?;
        finish(tx, back)?;
        assert_eq!(amount(tx, "설비사업부", 1)?, "300");
        assert_eq!(amount(tx, "부품사업부", 1)?, "0");
        agrees(tx, &views)?;
        Ok(())
    })?;
    db.audit()
}

#[test]
fn what_can_not_be_moved() -> Res<()> {
    let (mut db, _) = db()?;
    let (firm, item, draft) = step(&mut db, |tx| {
        let firm = firm(tx)?;
        let made = cost(tx, "6010", 700, Some(firm.parts), TODAY)?;
        entry::post(tx, &[made])?;
        let draft = cost(tx, "6010", 700, Some(firm.parts), TODAY)?;
        Ok((firm, counted(tx, made)?[0], counted(tx, draft)?[0]))
    })?;
    let mut tried = |ids: Vec<i64>, to: i64, date: &str, reason: &str| {
        let date = day(date);
        refusal(step(&mut db, |tx| shift(tx, &ids, to, date, reason)))
    };
    assert!(tried(vec![item], firm.machines, TODAY, " ").contains("사유"));
    assert!(tried(vec![item], firm.parts, TODAY, "가").contains("이미 그 부문"));
    assert!(tried(vec![draft], firm.machines, TODAY, "가").contains("전기한 손익의 줄"));
    assert!(tried(vec![item], firm.machines, "2026-12-23", "가").contains("전표일보다"));
    step(&mut db, |tx| {
        let other = field("move_id")
            .eq(tx.link(ITEM, item, "move_id")?)
            .and(field("account_type").not_in(RESULT));
        let other = tx.find(ITEM, other)?.unwrap();
        let wrong = tx.attempt(|tx| shift(tx, &[other], firm.machines, day(TODAY), "가"));
        assert!(refusal(wrong).contains("손익의 줄"));
        let own = tx.find(SETTINGS, Domain::All)?.unwrap();
        tx.set(SETTINGS, own, "lock_date", day(TODAY))?;
        let closed = tx.attempt(|tx| shift(tx, &[item], firm.machines, day(TODAY), "가"));
        assert!(refusal(closed).contains("마감"));
        // After what is closed it can: that is what it is for.
        shift(tx, &[item], firm.machines, day("2026-12-25"), "가")?;
        Ok(())
    })?;
    db.audit()
}
