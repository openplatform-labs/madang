//! Where the segment of a line comes from, and when it can't change any more.

use crate::setup::*;
use app_account::entry;
use app_stock::{count, returns, value};

#[test]
fn a_posted_line_stays_where_it_is() -> Res<()> {
    let (mut db, _) = db()?;
    let (firm, made) = step(&mut db, |tx| {
        let firm = firm(tx)?;
        let made = cost(tx, "6010", 1000, Some(firm.parts), TODAY)?;
        let line = counted(tx, made)?[0];
        // A draft may still change.
        tx.set(ITEM, line, OF, firm.machines)?;
        entry::post(tx, &[made])?;
        Ok((firm, made))
    })?;
    let moved = step(&mut db, |tx| {
        let line = counted(tx, made)?[0];
        assert_eq!(of(tx, ITEM, line)?, Some(firm.machines));
        tx.set(ITEM, line, OF, firm.parts)
    });
    assert!(refusal(moved).contains("부문 옮기기"));
    let cleared = step(&mut db, |tx| {
        let line = counted(tx, made)?[0];
        tx.set(ITEM, line, OF, Value::Null)
    });
    assert!(refusal(cleared).contains("전기한 전표"));
    step(&mut db, |tx| {
        tx.run_action(MOVE, "reset", &[made], &Vals::new())?;
        let line = counted(tx, made)?[0];
        tx.set(ITEM, line, OF, firm.parts)?;
        entry::post(tx, &[made])?;
        assert_eq!(of(tx, ITEM, line)?, Some(firm.parts));
        Ok(())
    })?;
    db.audit()
}

#[test]
fn an_order_line_changes_until_something_moves() -> Res<()> {
    let (mut db, _) = db()?;
    let (firm, sold, line) = step(&mut db, |tx| {
        let firm = firm(tx)?;
        let bought = ordered(tx, firm.shop, &[(firm.bolt, "10", "100")])?;
        receive(tx, bought, &["10"])?;
        let sold = sale(
            tx,
            vals! { "partner_id" => firm.customer },
            vals! { "product_id" => firm.bolt, "quantity" => 4, "unit_price" => 300 },
        )?;
        let line = tx.links("sale.order", sold, "line_ids")?[0];
        assert_eq!(of(tx, SALE_LINE, line)?, Some(firm.parts));
        let planned = tx
            .find(STOCK_MOVE, field("sale_line_id").eq(line))?
            .unwrap();
        tx.set(SALE_LINE, line, OF, firm.machines)?;
        // What is planned goes along.
        assert_eq!(of(tx, STOCK_MOVE, planned)?, Some(firm.machines));
        Ok((firm, sold, line))
    })?;
    step(&mut db, |tx| {
        deliver(tx, sold)?;
        let made = invoice(tx, sold)?;
        let item = counted(tx, made)?[0];
        assert_eq!(of(tx, ITEM, item)?, Some(firm.machines));
        Ok(())
    })?;
    let after = step(&mut db, |tx| tx.set(SALE_LINE, line, OF, firm.parts));
    assert!(refusal(after).contains("이미 입출고"));
    let draft = step(&mut db, |tx| {
        let item = tx.find(ITEM, field("sale_line_id").eq(line))?.unwrap();
        tx.set(ITEM, item, OF, firm.parts)
    });
    assert!(refusal(draft).contains("앞 문서"));
    step(&mut db, |tx| {
        let item = tx.find(ITEM, field("sale_line_id").eq(line))?.unwrap();
        let made = tx.link(ITEM, item, "move_id")?.unwrap();
        entry::post(tx, &[made])?;
        // The refund and what comes back follow, though the goods are of the parts by now.
        tx.run_action(MOVE, "reverse", &[made], &vals! { "date" => day(TODAY) })?;
        let back = tx.find(ITEM, field("refund_of").eq(item))?.unwrap();
        assert_eq!(of(tx, ITEM, back)?, Some(firm.machines));
        let went = tx
            .find(STOCK_MOVE, field("sale_line_id").eq(line))?
            .unwrap();
        let transfer = tx.link(STOCK_MOVE, went, "transfer_id")?.unwrap();
        let back = returns::create(tx, transfer, &[(went, dec("1"))])?;
        finish(tx, back)?;
        for change in tx.search("stock.value", field("move_id.transfer_id").eq(back))? {
            let entry = tx.link("stock.value", change, "entry_id")?.unwrap();
            for line in counted(tx, entry)? {
                assert_eq!(of(tx, ITEM, line)?, Some(firm.machines));
            }
        }
        assert!(goes_together(tx)? >= 4);
        Ok(())
    })?;
    db.audit()
}

/// The goods were ordered for one price and billed for another: the gap is of the line that was ordered.
#[test]
fn a_price_gap_belongs_to_what_was_ordered() -> Res<()> {
    let (mut db, views) = db()?;
    step(&mut db, |tx| {
        let firm = firm(tx)?;
        let bought = order(tx, firm.shop, &[(firm.bolt, "10", "100")])?;
        let line = lines(tx, bought)?[0];
        tx.set(LINE, line, OF, firm.machines)?;
        confirm(tx, bought)?;
        receive(tx, bought, &["10"])?;
        let made = bill(tx, bought)?;
        let item = tx.links(MOVE, made, "item_ids")?[0];
        assert_eq!(of(tx, ITEM, item)?, Some(firm.machines));
        tx.set(ITEM, item, "unit_price", dec("130"))?;
        entry::post(tx, &[made])?;
        let gap = tx.search(ITEM, field("gap_cost_line_id").eq(line))?;
        assert!(!gap.is_empty());
        for gap in gap {
            assert_eq!(of(tx, ITEM, gap)?, Some(firm.machines));
        }
        agrees(tx, &views)?;
        Ok(())
    })?;
    db.audit()
}

#[test]
fn counts_go_to_the_category_or_to_what_is_common() -> Res<()> {
    let (mut db, views) = db()?;
    step(&mut db, |tx| {
        let firm = firm(tx)?;
        let other = apart(tx, "기타")?;
        let tape = product(tx, "테이프", "0")?;
        tx.set("product.product", tape, "category_id", other)?;
        let goods = [(firm.bolt, "10", "100"), (tape, "10", "100")];
        let bought = ordered(tx, firm.shop, &goods)?;
        receive(tx, bought, &["10", "10"])?;
        let today = tx.today();
        for (product, own) in [(firm.bolt, firm.parts), (tape, firm.common)] {
            let place = field("product_id")
                .eq(product)
                .and(field("transfer_id.purchase_id").eq(bought));
            let went = tx.find(STOCK_MOVE, place)?.unwrap();
            let location = tx.link(STOCK_MOVE, went, "target_id")?;
            let location = match location {
                Some(location) => location,
                None => tx.link(STOCK_MOVE, went, "transfer_id.target_id")?.unwrap(),
            };
            let vals = vals! { "location_id" => location, "product_id" => product };
            let counted_as = tx.create("stock.count", vals)?;
            count::enter(tx, counted_as, dec("7"))?;
            count::post(tx, counted_as, today)?;
            value::revalue(tx, product, dec("90"), today, "조정")?;
            let changes = field("product_id")
                .eq(product)
                .and(field("kind").is_in(["loss", "revalue"]));
            let changes = tx.search("stock.value", changes)?;
            assert_eq!(changes.len(), 2);
            for change in changes {
                let entry = tx.link("stock.value", change, "entry_id")?.unwrap();
                let lines = counted(tx, entry)?;
                assert!(!lines.is_empty());
                for line in lines {
                    assert_eq!(of(tx, ITEM, line)?, Some(own));
                }
            }
        }
        agrees(tx, &views)?;
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_project_decides_and_what_has_begun_stays() -> Res<()> {
    let (mut db, _) = db()?;
    let (firm, job, begun, open) = step(&mut db, |tx| {
        let firm = firm(tx)?;
        let maker = person(tx, "설비담당", "machines", None)?;
        let (job, part) = project(tx, Some(firm.machines), maker)?;
        let mut orders = Vec::new();
        for _ in 0..2 {
            let bought = order(tx, firm.shop, &[(firm.bolt, "10", "100")])?;
            let line = lines(tx, bought)?[0];
            tx.set(LINE, line, app_job::OF, part)?;
            assert_eq!(of(tx, LINE, line)?, Some(firm.machines));
            confirm(tx, bought)?;
            orders.push(bought);
        }
        receive(tx, orders[0], &["4"])?;
        Ok((firm, job, orders[0], orders[1]))
    })?;
    let chosen = step(&mut db, |tx| {
        let line = lines(tx, open)?[0];
        tx.set(LINE, line, OF, firm.parts)
    });
    assert!(refusal(chosen).contains("프로젝트"));
    step(&mut db, |tx| {
        tx.set(JOB, job, OF, firm.common)?;
        for (order, own) in [(begun, firm.machines), (open, firm.common)] {
            let line = lines(tx, order)?[0];
            assert_eq!(of(tx, LINE, line)?, Some(own));
            receive(tx, order, &["6"])?;
            for went in tx.search(STOCK_MOVE, field("purchase_line_id").eq(line))? {
                assert_eq!(of(tx, STOCK_MOVE, went)?, Some(own));
            }
            let made = bill(tx, order)?;
            entry::post(tx, &[made])?;
            let item = tx.links(MOVE, made, "item_ids")?[0];
            assert_eq!(of(tx, ITEM, item)?, Some(own));
        }
        // Without one of its own it says nothing, and the goods do.
        tx.set(JOB, job, OF, Value::Null)?;
        let part = tx.links(JOB, job, "element_ids")?[0];
        let bought = order(tx, firm.shop, &[(firm.bolt, "10", "100")])?;
        let line = lines(tx, bought)?[0];
        tx.set(LINE, line, app_job::OF, part)?;
        assert_eq!(of(tx, LINE, line)?, Some(firm.parts));
        Ok(())
    })?;
    db.audit()
}

#[test]
fn nothing_before_the_first_day() -> Res<()> {
    let (mut db, _) = db()?;
    step(&mut db, |tx| {
        let firm = firm(tx)?;
        begin(tx, "2026-12-20", Some(firm.common))?;
        let early = cost(tx, "6010", 1000, Some(firm.parts), "2026-12-19")?;
        let late = cost(tx, "6010", 1000, Some(firm.parts), "2026-12-20")?;
        entry::post(tx, &[early, late])?;
        let line = counted(tx, early)?[0];
        assert_eq!(of(tx, ITEM, line)?, None);
        let line = counted(tx, late)?[0];
        assert_eq!(of(tx, ITEM, line)?, Some(firm.parts));
        // An earlier day later fills nothing.
        begin(tx, "2026-01-01", Some(firm.common))?;
        let line = counted(tx, early)?[0];
        assert_eq!(of(tx, ITEM, line)?, None);
        // Nor has any other line of the entries one.
        let others = field("account_type").not_in(RESULT).and(field(OF).is_set());
        assert_eq!(tx.count(ITEM, others)?, 0);
        Ok(())
    })?;
    db.audit()
}

/// The account speaks last, and later settings move nothing.
#[test]
fn the_account_speaks_after_the_people() -> Res<()> {
    let (mut db, _) = db()?;
    let (firm, maker, clerk) = step(&mut db, |tx| {
        let firm = firm(tx)?;
        let rent = tx.xid("account.account/6100")?;
        first(tx, "account", rent, firm.common)?;
        let maker = person(tx, "설비담당", "machines", Some(firm.machines))?;
        let clerk = person(tx, "회계담당", "books", None)?;
        Ok((firm, maker, clerk))
    })?;
    let mut made = Vec::new();
    for (user, code, own) in [
        (maker, "6100", Some(firm.machines)),
        (clerk, "6100", Some(firm.common)),
        (clerk, "6010", None),
    ] {
        made.push(db.run(&Ctx::user(user), |tx| {
            let made = cost(tx, code, 1000, None, TODAY)?;
            entry::post(tx, &[made])?;
            let line = counted(tx, made)?[0];
            assert_eq!(of(tx, ITEM, line)?, own, "{code}");
            Ok((line, own))
        })?);
    }
    step(&mut db, |tx| {
        let all = tx.search(FIRST, Domain::All)?;
        tx.write(FIRST, &all, vals! { OF => firm.parts })?;
        for (line, own) in made {
            assert_eq!(of(tx, ITEM, line)?, own);
        }
        Ok(())
    })?;
    db.audit()
}
