use crate::setup::{dec, empty, planned, product, received, refused, state, step, stock, tracked};
use app_stock::transfer::Kind;
use app_stock::{complete, count, levels, location, lot, quant, shift};
use mbase::{Dec, Res};
use mkernel::*;

fn on_hand(tx: &mut Tx, product: i64) -> Res<String> {
    Ok(levels::of(tx, product, None)?.on_hand.to_string())
}

fn quant_of(tx: &mut Tx, product: i64, place: i64) -> Res<i64> {
    let here = field("product_id")
        .eq(product)
        .and(field("location_id").eq(place));
    Ok(tx.find(quant::MODEL, here)?.unwrap_or(0))
}

#[test]
fn a_count_books_only_the_difference() -> Res<()> {
    let mut db = empty()?;
    let (paper, pen) = step(&mut db, |tx| {
        let goods = (product(tx, "종이", "100")?, product(tx, "펜", "10")?);
        received(tx, &[(goods.0, "10", "100"), (goods.1, "7", "10")])?;
        Ok(goods)
    })?;
    let counts = step(&mut db, |tx| {
        let place = stock(tx)?;
        let counts = count::plan(tx, place)?;
        // Who starts twice goes on with the same.
        assert_eq!(count::plan(tx, place)?, counts);
        Ok(counts)
    })?;
    assert_eq!(counts.len(), 2);
    assert!(refused(&mut db, |tx| count::post(tx, counts[0], tx.today()))?.contains("실제 수량"));
    step(&mut db, |tx| {
        count::enter(tx, counts[0], dec("8")?)?;
        count::enter(tx, counts[1], dec("7")?)
    })?;
    // Four go out between counting and posting. They were still there when somebody counted.
    step(&mut db, |tx| {
        let sale = planned(tx, Kind::Out, &[(paper, "4")])?;
        let today = tx.today();
        complete::complete(tx, sale, today)
    })?;
    step(&mut db, |tx| {
        let today = tx.today();
        for id in &counts {
            count::post(tx, *id, today)?;
        }
        assert_eq!(on_hand(tx, paper)?, "4");
        assert_eq!(on_hand(tx, pen)?, "7");
        // Where nothing was wrong nothing is booked.
        assert_eq!(tx.link(count::MODEL, counts[1], "move_id")?, None);
        let lost = tx.link(count::MODEL, counts[0], "move_id")?;
        let entry = tx
            .find("stock.value", field("move_id").eq(lost))?
            .unwrap_or(0);
        assert_eq!(tx.text("stock.value", entry, "kind")?, "loss");
        assert_eq!(tx.dec("stock.value", entry, "total")?, dec("-200")?);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_count_may_take_what_is_set_aside() -> Res<()> {
    let mut db = empty()?;
    let (paper, sale, count) = step(&mut db, |tx| {
        let paper = product(tx, "종이", "100")?;
        received(tx, &[(paper, "10", "100")])?;
        let sale = planned(tx, Kind::Out, &[(paper, "9")])?;
        let place = stock(tx)?;
        Ok((paper, sale, count::plan(tx, place)?[0]))
    })?;
    step(&mut db, |tx| {
        count::enter(tx, count, dec("6")?)?;
        let today = tx.today();
        count::post(tx, count, today)?;
        assert_eq!(state(tx, sale)?, "partial");
        assert_eq!(levels::of(tx, paper, None)?.reserved, dec("6")?);
        Ok(())
    })?;
    // Found again, and at once for who waits.
    step(&mut db, |tx| {
        let vals = vals! {
            "product_id" => paper, "location_id" => stock(tx)?, "counted" => 11,
        };
        let count = tx.create(count::MODEL, vals)?;
        assert_eq!(tx.dec(count::MODEL, count, "difference")?, dec("5")?);
        let today = tx.today();
        count::post(tx, count, today)?;
        assert_eq!(state(tx, sale)?, "ready");
        Ok(())
    })?;
    db.audit()
}

#[test]
fn what_left_after_counting_can_not_be_missing_too() -> Res<()> {
    let mut db = empty()?;
    let words = refused(&mut db, |tx| {
        let paper = product(tx, "종이", "100")?;
        received(tx, &[(paper, "10", "100")])?;
        let place = stock(tx)?;
        let count = count::plan(tx, place)?[0];
        count::enter(tx, count, dec("3")?)?;
        let sale = planned(tx, Kind::Out, &[(paper, "5")])?;
        let today = tx.today();
        complete::complete(tx, sale, today)?;
        count::post(tx, count, today)
    })?;
    assert_eq!(
        words,
        "'종이'은(는) 센 뒤에 나가서 5만 남았습니다. 다시 세어 주십시오."
    );
    db.audit()
}

#[test]
fn tracked_goods_are_counted_by_number() -> Res<()> {
    let mut db = empty()?;
    let ink = step(&mut db, |tx| tracked(tx, "잉크", "lot"))?;
    let count = |tx: &mut Tx, lot: Option<i64>| {
        let vals = vals! {
            "product_id" => ink, "location_id" => stock(tx)?, "lot_id" => lot, "counted" => 3,
        };
        tx.create(count::MODEL, vals)
    };
    assert!(refused(&mut db, |tx| count(tx, None))?.contains("번호별로 셉니다"));
    step(&mut db, |tx| {
        let company = tx.xid("base.company")?;
        let lot = lot::find_or_create(tx, ink, company, "가")?;
        let id = count(tx, Some(lot))?;
        let today = tx.today();
        count::post(tx, id, today)?;
        assert_eq!(tx.dec("stock.lot", lot, "quantity")?, dec("3")?);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn goods_are_moved_and_thrown_away_where_they_lie() -> Res<()> {
    let mut db = empty()?;
    let (paper, place, shelf) = step(&mut db, |tx| {
        let paper = product(tx, "종이", "100")?;
        let place = stock(tx)?;
        let vals = vals! { "name" => "선반", "parent_id" => place };
        let shelf = tx.create(location::MODEL, vals)?;
        received(tx, &[(paper, "10", "100")])?;
        let quant = quant_of(tx, paper, place)?;
        let today = tx.today();
        shift::shift(tx, quant, shelf, dec("6")?, today, "")?;
        Ok((paper, place, shelf))
    })?;
    // The older ones lie on the shelf below, but what is torn lies here.
    step(&mut db, |tx| {
        received(tx, &[(paper, "5", "100")])?;
        let quant = quant_of(tx, paper, place)?;
        let (scrap, today) = (location::scrap(tx)?, tx.today());
        let transfer = shift::shift(tx, quant, scrap, dec("2")?, today, "찢어짐")?;
        assert_eq!(tx.text("stock.transfer", transfer, "kind")?, "scrap");
        assert_eq!(tx.dec(quant::MODEL, quant, "quantity")?, dec("7")?);
        let shelf = quant_of(tx, paper, shelf)?;
        assert_eq!(tx.dec(quant::MODEL, shelf, "quantity")?, dec("6")?);
        assert_eq!(on_hand(tx, paper)?, "13");
        Ok(())
    })?;
    let words = refused(&mut db, |tx| {
        let quant = quant_of(tx, paper, place)?;
        let today = tx.today();
        shift::shift(tx, quant, shelf, dec("7.5")?, today, "")
    })?;
    assert_eq!(words, "'종이'은(는) 이 위치에 7만 있습니다.");
    // What is moved stays set aside for who waits for it, and a move alone changes no value.
    step(&mut db, |tx| {
        let sale = planned(tx, Kind::Out, &[(paper, "13")])?;
        let quant = quant_of(tx, paper, place)?;
        let today = tx.today();
        let entries = tx.count("stock.value", Domain::All)?;
        shift::shift(tx, quant, shelf, dec("7")?, today, "")?;
        assert_eq!(tx.count("stock.value", Domain::All)?, entries);
        assert_eq!(state(tx, sale)?, "ready");
        assert_eq!(quant_of(tx, paper, place)?, 0);
        assert_eq!(levels::of(tx, paper, None)?.free, Dec::ZERO);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_count_without_a_number_is_no_count() -> Res<()> {
    let mut db = empty()?;
    let id = step(&mut db, |tx| {
        let paper = product(tx, "종이", "100")?;
        received(tx, &[(paper, "10", "100")])?;
        let place = stock(tx)?;
        Ok(count::plan(tx, place)?[0])
    })?;
    let entered = |counted: Value| {
        let row = vals! { "id" => id, "counted" => counted };
        vals! { "counts" => vec![Cmd::Create(row)] }
    };
    let args = entered(Value::Null);
    let told = refused(&mut db, |tx| {
        tx.run_action(count::MODEL, "enter", &[id], &args)
    })?;
    assert!(told.contains("'실제 수량'을 적으십시오."), "{told}");
    let args = entered(Value::from(Dec::ZERO));
    let told = step(&mut db, |tx| {
        tx.run_action(count::MODEL, "enter", &[id], &args)
    })?;
    assert_eq!(told, Outcome::Notice("1건을 적었습니다.".to_string()));
    Ok(())
}
