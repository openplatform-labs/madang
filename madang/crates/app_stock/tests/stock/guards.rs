//! What can't be changed any more, and what the invariants would say if it was.

use crate::setup::{dec, empty, line, planned, product, received, refused, step, stock, tracked};
use app_stock::transfer::Kind;
use app_stock::{check, complete, location, quant, steps, warehouse};
use mbase::{Error, Res};
use mkernel::*;

#[test]
fn a_product_keeps_what_its_quantities_mean() -> Res<()> {
    let mut db = empty()?;
    let (paper, ink) = step(&mut db, |tx| {
        Ok((product(tx, "종이", "100")?, tracked(tx, "잉크", "lot")?))
    })?;
    let change = |name: &'static str, value: Value| {
        move |tx: &mut Tx| tx.set("product.product", paper, name, value)
    };
    let kilogram = step(&mut db, |tx| {
        let kilogram = tx.xid("base.unit/kg")?;
        // As long as nothing has happened everything can still be put right.
        tx.set("product.product", paper, "unit_id", kilogram)?;
        let piece = tx.xid("base.unit/piece")?;
        tx.set("product.product", paper, "unit_id", piece)?;
        Ok(kilogram)
    })?;
    let transfer = step(&mut db, |tx| planned(tx, Kind::Out, &[(paper, "1")]))?;
    for (name, value) in [
        ("unit_id", Value::from(kilogram)),
        ("type", Value::from("service")),
        ("is_stocked", Value::from(false)),
    ] {
        let words = refused(&mut db, change(name, value))?;
        assert!(words.contains("바꿀 수 없습니다"), "{name}: {words}");
    }
    assert!(refused(&mut db, change("tracking", Value::from("lot")))?.contains("추적"));
    // Without stock and plans it can be followed from now on, although something has happened.
    step(&mut db, |tx| steps::cancel(tx, transfer))?;
    step(&mut db, change("tracking", Value::from("lot")))?;
    assert!(
        refused(&mut db, |tx| tx.set(
            "product.product",
            ink,
            "is_stocked",
            false
        ))?
        .contains("번호로 추적")
    );
    db.audit()
}

#[test]
fn a_unit_that_was_moved_in_only_gets_finer() -> Res<()> {
    let mut db = empty()?;
    let piece = step(&mut db, |tx| {
        let paper = product(tx, "종이", "100")?;
        received(tx, &[(paper, "3", "100")])?;
        tx.xid("base.unit/piece")
    })?;
    let set = |text: &'static str| move |tx: &mut Tx| tx.set("uom.uom", piece, "step", dec(text)?);
    assert_eq!(
        refused(&mut db, set("2"))?,
        "수량이 3인 입출고가 있어 '반올림 단위'를 이 값으로 바꿀 수 없습니다. 더 작은 값을 적어 주십시오."
    );
    step(&mut db, set("0.01"))?;
    db.audit()
}

#[test]
fn what_is_confirmed_stays_as_it_is() -> Res<()> {
    let mut db = empty()?;
    let (paper, pen, sale) = step(&mut db, |tx| {
        let goods = (product(tx, "종이", "100")?, product(tx, "펜", "10")?);
        received(tx, &[(goods.0, "9", "100")])?;
        Ok((goods.0, goods.1, planned(tx, Kind::Out, &[(goods.0, "4")])?))
    })?;
    let own = step(&mut db, |tx| line(tx, sale))?;
    let words = refused(&mut db, |tx| tx.delete("stock.transfer", &[sale]))?;
    assert_eq!(words, "확정한 입출고는 지울 수 없습니다. 취소하십시오.");
    assert!(refused(&mut db, |tx| tx.delete("stock.move", &[own]))?.contains("지울 수 없습니다"));
    assert!(refused(&mut db, |tx| tx.set("stock.move", own, "product_id", pen))?.contains("상품"));
    assert!(
        refused(&mut db, |tx| {
            let scrap = location::scrap(tx)?;
            tx.set("stock.transfer", sale, "target_id", scrap)
        })?
        .contains("위치는 바꿀 수 없습니다")
    );
    // A quantity can change, and the reservation goes with it.
    step(&mut db, |tx| {
        tx.set("stock.move", own, "quantity", 7)?;
        assert_eq!(tx.dec("stock.move", own, "reserved")?, dec("7")?);
        tx.set("stock.move", own, "quantity", 2)?;
        assert_eq!(tx.dec("stock.move", own, "reserved")?, dec("2")?);
        // What is added is confirmed with the rest.
        let vals = vals! { "transfer_id" => sale, "product_id" => paper, "quantity" => 20 };
        let more = tx.create("stock.move", vals)?;
        assert_eq!(tx.text("stock.move", more, "state")?, "partial");
        assert_eq!(tx.text("stock.transfer", sale, "state")?, "partial");
        steps::cancel(tx, sale)
    })?;
    let words = refused(&mut db, |tx| {
        let today = tx.today();
        complete::complete(tx, sale, today)
    })?;
    assert_eq!(words, "이미 끝난 입출고입니다.");
    db.audit()
}

#[test]
fn drafts_come_and_go() -> Res<()> {
    let mut db = empty()?;
    let draft = |tx: &mut Tx| {
        let paper = product(tx, "종이", "100")?;
        let move_ids = vec![Cmd::Create(
            vals! { "product_id" => paper, "quantity" => 2 },
        )];
        tx.create(
            "stock.transfer",
            vals! { "kind" => "out", "move_ids" => move_ids },
        )
    };
    step(&mut db, |tx| {
        let transfer = draft(tx)?;
        tx.delete("stock.transfer", &[transfer])?;
        assert_eq!(tx.count("stock.move", Domain::All)?, 0);
        let vals = vals! { "kind" => "out" };
        let empty = tx.create("stock.transfer", vals)?;
        steps::cancel(tx, empty)
    })?;
    let words = refused(&mut db, |tx| {
        let empty = tx.create("stock.transfer", vals! { "kind" => "in" })?;
        steps::confirm(tx, empty)
    })?;
    assert_eq!(words, "품목이 없습니다. 상품과 수량을 먼저 적으십시오.");
    let words = refused(&mut db, |tx| {
        let transfer = draft(tx)?;
        let tomorrow = tx.today().add_days(1)?;
        complete::complete(tx, transfer, tomorrow)
    })?;
    assert_eq!(words, "'완료일'은 오늘보다 늦을 수 없습니다.");
    db.audit()
}

#[test]
fn a_transfer_goes_where_its_kind_goes() -> Res<()> {
    let mut db = empty()?;
    for (kind, target, words) in [
        ("out", "inside", "출고는"),
        ("in", "stock.customer", "입고는"),
        ("internal", "stock.scrap", "이동은"),
        ("scrap", "stock.customer", "폐기는"),
        ("internal", "stock", "출발 위치와 같습니다"),
        ("internal", "view", "고를 수 없습니다"),
    ] {
        let text = refused(&mut db, |tx| {
            let here = stock(tx)?;
            let target = match target {
                "stock" => here,
                "view" => tx.link(location::MODEL, here, "parent_id")?.unwrap_or(0),
                "inside" => tx.create(
                    location::MODEL,
                    vals! { "name" => "안", "parent_id" => here },
                )?,
                key => tx.xid(key)?,
            };
            tx.create(
                "stock.transfer",
                vals! { "kind" => kind, "target_id" => target },
            )
        })?;
        assert!(text.contains(words), "{kind}: {text}");
    }
    Ok(())
}

#[test]
fn places_with_goods_stay() -> Res<()> {
    let mut db = empty()?;
    let shelf = step(&mut db, |tx| {
        let here = stock(tx)?;
        let paper = product(tx, "종이", "100")?;
        let shelf = tx.create(
            location::MODEL,
            vals! { "name" => "선반", "parent_id" => here },
        )?;
        received(tx, &[(paper, "9", "100")])?;
        let quant = tx.find(quant::MODEL, Domain::All)?.unwrap_or(0);
        let today = tx.today();
        app_stock::shift::shift(tx, quant, shelf, dec("9")?, today, "")?;
        Ok(shelf)
    })?;
    assert!(
        refused(&mut db, |tx| tx.set(
            location::MODEL,
            shelf,
            "active",
            false
        ))?
        .contains("재고")
    );
    assert!(
        !refused(&mut db, |tx| tx.set(location::MODEL, shelf, "kind", "view"))?
            .contains("not refused")
    );
    assert!(
        refused(&mut db, |tx| {
            let company = tx.xid("base.company")?;
            let own = warehouse::of_company(tx, company)?;
            tx.set(warehouse::MODEL, own, "active", false)
        })?
        .contains("재고가 있어")
    );
    db.audit()
}

/// Breaks something behind the back of the rules and gives what the check says.
fn broken<F: FnOnce(&mut Tx) -> Res<()>>(work: F) -> Res<String> {
    let mut db = empty()?;
    step(&mut db, |tx| {
        let paper = product(tx, "종이", "100")?;
        received(tx, &[(paper, "9", "100")])?;
        planned(tx, Kind::Out, &[(paper, "4")])?;
        planned(tx, Kind::Out, &[(paper, "8")])
    })?;
    let mut said = String::new();
    // Not stored, as other checks may refuse it at the end.
    let _ = db.run(&Ctx::system(), |tx| {
        work(tx)?;
        said = match check::invariants(tx) {
            Err(Error::Bug(text)) => text,
            other => format!("nothing: {other:?}"),
        };
        Err::<(), Error>(Error::Invalid("undone".to_string()))
    });
    Ok(said)
}

#[test]
fn the_check_sees_what_is_wrong() -> Res<()> {
    let first =
        |tx: &mut Tx, model: &str| -> Res<i64> { Ok(tx.find(model, Domain::All)?.unwrap_or(0)) };
    assert_eq!(broken(|_| Ok(()))?, "nothing: Ok(())");
    let more = broken(|tx| {
        let quant = first(tx, "stock.quant")?;
        tx.set("stock.quant", quant, "quantity", 10)
    })?;
    assert!(more.contains("내역의 합"), "{more}");
    let forgotten = broken(|tx| {
        let waiting = tx.find(
            "stock.move",
            field("state").eq("ready").and(field("kind").eq("out")),
        )?;
        tx.set("stock.move", waiting.unwrap_or(0), "state", "waiting")
    })?;
    assert!(forgotten.contains("waiting 품목"), "{forgotten}");
    let unvalued = broken(|tx| {
        let entry = first(tx, "stock.value")?;
        tx.delete("stock.value", &[entry])
    })?;
    assert!(unvalued.contains("금액 내역이 1건"), "{unvalued}");
    let wrong_value = broken(|tx| {
        let entry = first(tx, "stock.value")?;
        tx.set("stock.value", entry, "value_after", 1)
    })?;
    assert!(wrong_value.contains("잔액"), "{wrong_value}");
    let wrong_state = broken(|tx| {
        let transfer = tx.find("stock.transfer", field("state").eq("ready"))?;
        tx.set("stock.transfer", transfer.unwrap_or(0), "state", "partial")
    })?;
    assert!(wrong_state.contains("상태는 partial"), "{wrong_state}");
    Ok(())
}
