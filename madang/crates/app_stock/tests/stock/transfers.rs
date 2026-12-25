use crate::setup::{dec, empty, line, planned, product, received, refused, state, step};
use app_stock::complete::{self, Entry, Rest};
use app_stock::levels;
use app_stock::transfer::Kind;
use mbase::{Dec, Res};
use mkernel::*;

#[test]
fn goods_come_and_go() -> Res<()> {
    let mut db = empty()?;
    let paper = step(&mut db, |tx| product(tx, "종이", "100"))?;
    let out = step(&mut db, |tx| planned(tx, Kind::Out, &[(paper, "8")]))?;
    step(&mut db, |tx| {
        assert_eq!(state(tx, out)?, "waiting");
        let levels = levels::of(tx, paper, None)?;
        assert_eq!(levels.going, dec("8")?);
        assert_eq!(levels.forecast()?, dec("-8")?);
        Ok(())
    })?;
    step(&mut db, |tx| received(tx, &[(paper, "5", "120")]))?;
    step(&mut db, |tx| {
        assert_eq!(state(tx, out)?, "partial");
        let levels = levels::of(tx, paper, None)?;
        assert_eq!((levels.on_hand, levels.free), (dec("5")?, Dec::ZERO));
        assert_eq!(tx.dec("product.product", paper, "cost")?, dec("120")?);
        Ok(())
    })?;
    let text = refused(&mut db, |tx| {
        let today = tx.today();
        complete::complete(tx, out, today)
    })?;
    assert_eq!(text, "'종이': 3 개 모자랍니다(5 개 있음).");
    let later = step(&mut db, |tx| {
        let entry = Entry {
            move_id: line(tx, out)?,
            quantity: dec("5")?,
            lots: Vec::new(),
        };
        let today = tx.today();
        complete::complete_with(tx, out, &[entry], Rest::Later, today)
    })?;
    let later = later.unwrap_or(0);
    step(&mut db, |tx| {
        assert_eq!(state(tx, out)?, "done");
        assert_eq!(state(tx, later)?, "waiting");
        assert_eq!(
            tx.link("stock.transfer", later, "backorder_of_id")?,
            Some(out)
        );
        let rest = line(tx, later)?;
        assert_eq!(tx.dec("stock.move", rest, "needed")?, dec("3")?);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn lowering_an_order_frees_goods() -> Res<()> {
    let mut db = empty()?;
    let paper = step(&mut db, |tx| product(tx, "종이", "100"))?;
    let order = step(&mut db, |tx| {
        tx.create("test.line", vals! { "name" => "주문" })
    })?;
    step(&mut db, |tx| received(tx, &[(paper, "9", "120")]))?;
    for quantity in ["4", "3", "5", "1"] {
        step(&mut db, |tx| {
            let mut plan = crate::setup::plan_of(tx, Kind::Out, &[(paper, quantity)])?;
            for want in &mut plan.wants {
                want.set.put("order_line_id", order);
            }
            app_stock::plan::cover(tx, &plan, "order_line_id")
        })?;
    }
    Ok(())
}
