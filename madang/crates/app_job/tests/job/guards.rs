//! What stands on an element stays there, and what comes from it goes along.

use crate::setup::*;
use app_account::entry;
use app_job::OF;
use mbase::Res;
use mkernel::*;

/// An order for a service with a posted bill.
fn billed(tx: &mut Tx) -> Res<(i64, i64, i64)> {
    let (own, shop) = setup(tx)?;
    let work = service(tx, "제작")?;
    let order = buy(tx, shop, own, &[(work, "1", "100000")])?;
    let bill = draft(tx, order, "1", TODAY)?;
    entry::post(tx, &[bill])?;
    Ok((own, order, bill))
}

#[test]
fn what_is_posted_stays_where_it_is() -> Res<()> {
    let mut db = db()?;
    let (own, order, bill) = step(&mut db, billed)?;
    let words = refusal(step(&mut db, |tx| {
        let other = beside(tx, own)?;
        let item = tx.links(MOVE, bill, "item_ids")?[0];
        tx.set(ITEM, item, OF, other)
    }));
    assert!(words.contains("'작업'은 바꿀 수 없습니다"), "{words}");
    let words = refusal(step(&mut db, |tx| {
        let other = beside(tx, own)?;
        let line = lines(tx, order)?[0];
        tx.set(LINE, line, OF, other)
    }));
    assert!(words.contains("전기한 품목의 '작업'은"), "{words}");
    close(db)
}

/// Also what nobody notices at the time is found later.
#[test]
fn an_audit_finds_a_posted_line_that_was_moved() -> Res<()> {
    let mut db = db()?;
    let made = step(&mut db, |tx| {
        let (own, _) = setup(tx)?;
        let made = by_hand(tx, own)?;
        entry::post(tx, &[made])?;
        Ok(made)
    })?;
    let moved = step(&mut db, |tx| {
        let line = tx.links(MOVE, made, "line_ids")?[0];
        let own = tx.link(ITEM, line, OF)?.unwrap();
        let other = beside(tx, own)?;
        tx.set(ITEM, line, OF, other)
    });
    let words = refusal(moved);
    assert!(words.contains("전기한 전표의 '작업'은"), "{words}");
    // Back to a draft it is free, and posting it again closes it again.
    step(&mut db, |tx| {
        tx.run_action(MOVE, "reset", &[made], &Vals::new())?;
        let line = tx.links(MOVE, made, "line_ids")?[0];
        let own = tx.link(ITEM, line, OF)?.unwrap();
        let other = beside(tx, own)?;
        tx.set(ITEM, line, OF, other)?;
        entry::post(tx, &[made])?;
        assert_eq!(told(tx, own)?, ["0", "0", "0"]);
        assert_eq!(told(tx, other)?, ["0", "0", "70000"]);
        Ok(())
    })?;
    close(db)
}

/// Until something has happened, everything that is open goes along with the order.
#[test]
fn an_open_order_may_go_to_another_element() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let (own, shop) = setup(tx)?;
        let other = beside(tx, own)?;
        let (steel, work) = (product(tx, "강판", "0")?, service(tx, "제작")?);
        let order = buy(tx, shop, own, &[(steel, "2", "500"), (work, "1", "300")])?;
        let bill = app_purchase::bill::create(
            tx,
            &[order],
            app_purchase::bill::What::Owed,
            Some(day(TODAY)),
            "",
        )?[0];
        for line in lines(tx, order)? {
            tx.set(LINE, line, OF, other)?;
        }
        for item in tx.links(MOVE, bill, "item_ids")? {
            assert_eq!(tx.link(ITEM, item, OF)?, Some(other));
        }
        for transfer in expected(tx, order)? {
            for own in tx.links("stock.transfer", transfer, "move_ids")? {
                assert_eq!(tx.link(STOCK_MOVE, own, OF)?, Some(other));
            }
        }
        assert_eq!(told(tx, own)?, ["0", "0", "0"]);
        assert_eq!(told(tx, other)?, ["1300", "0", "0"]);
        // The bill can't go another way than its order.
        let item = tx.links(MOVE, bill, "item_ids")?[0];
        let words = refusal(tx.attempt(|tx| tx.set(ITEM, item, OF, own)));
        assert!(words.contains("이 줄이 나온 문서와 다릅니다"), "{words}");
        Ok(())
    })?;
    close(db)
}

#[test]
fn a_finished_project_takes_nothing_new() -> Res<()> {
    let mut db = db()?;
    let (own, order, late) = step(&mut db, |tx| {
        let (own, shop) = setup(tx)?;
        let work = service(tx, "제작")?;
        let order = buy(tx, shop, own, &[(work, "1", "100000")])?;
        let late = draft_order(tx, shop, own, &[(work, "1", "5")])?;
        let job = tx.link(ELEMENT, own, "job_id")?.unwrap();
        tx.run_action(JOB, "finish", &[job], &Vals::new())?;
        Ok((own, order, late))
    })?;
    let words = refusal(step(&mut db, |tx| confirm(tx, late)));
    assert!(words.contains("준공한 프로젝트"), "{words}");
    let words = refusal(step(&mut db, |tx| by_hand(tx, own)));
    assert!(words.contains("준공한 프로젝트"), "{words}");
    // The bill for what was ordered before still comes.
    step(&mut db, |tx| {
        let bill = draft(tx, order, "1", TODAY)?;
        entry::post(tx, &[bill])?;
        assert_eq!(told(tx, own)?, ["0", "0", "100000"]);
        Ok(())
    })?;
    close(db)
}

/// From the order of the customer to the invoice and the delivery.
#[test]
fn a_sale_goes_the_same_way() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let (own, shop) = setup(tx)?;
        let steel = product(tx, "강판", "0")?;
        let bought = buy(tx, shop, own, &[(steel, "3", "1000")])?;
        receive(tx, bought, &["3"])?;
        let line = Cmd::Create(vals! {
            "product_id" => steel, "quantity" => 2, "unit_price" => 5000, OF => own,
        });
        let vals = vals! { "partner_id" => vendor(tx, "새봄상사")?, "line_ids" => vec![line], "user_id" => Value::Null };
        let order = tx.create("sale.order", vals)?;
        tx.run_action("sale.order", "confirm", &[order], &Vals::new())?;
        let went = tx.search(STOCK_MOVE, field("sale_line_id.order_id").eq(order))?;
        assert_eq!(went.len(), 1);
        assert_eq!(tx.link(STOCK_MOVE, went[0], OF)?, Some(own));
        let transfer = tx.link(STOCK_MOVE, went[0], "transfer_id")?.unwrap();
        finish(tx, transfer)?;
        // What was sold from the stock is the cost of the work.
        assert_eq!(told(tx, own)?, ["0", "1000", "2000"]);
        Ok(())
    })?;
    close(db)
}
