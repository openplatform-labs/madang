//! Who may do what.

use crate::setup::*;
use app_account::entry;
use app_purchase::bill::{What, create};
use app_purchase::{MANAGER, USER};
use mbase::{Error, Res};
use mkernel::*;

fn person(tx: &mut Tx, login: &str, group: &str) -> Res<i64> {
    let group = tx.find("res.groups", field("code").eq(group))?;
    let vals = vals! {
        "name" => login, "login" => login, "password" => "x",
        "group_ids" => vec![group.unwrap()],
    };
    tx.create("res.users", vals)
}

fn denied<T: std::fmt::Debug>(result: Res<T>) {
    assert!(matches!(result, Err(Error::Access(_))), "{result:?}");
}

struct Staff {
    buyer: Ctx,
    boss: Ctx,
    keeper: Ctx,
    reader: Ctx,
    clerk: Ctx,
    shop: i64,
    paper: i64,
}

fn office() -> Res<(Db, Staff)> {
    let mut db = empty()?;
    let staff = db.run(&Ctx::system(), |tx| {
        let company = tx.xid("base.company")?;
        tx.set("res.company", company, "purchase_limit", 1000)?;
        Ok(Staff {
            buyer: Ctx::user(person(tx, "buyer", USER)?),
            boss: Ctx::user(person(tx, "boss", MANAGER)?),
            keeper: Ctx::user(person(tx, "keeper", app_stock::USER)?),
            reader: Ctx::user(person(tx, "reader", app_account::READER)?),
            clerk: Ctx::user(person(tx, "clerk", app_base::USER)?),
            shop: vendor(tx, "가온지업")?,
            paper: product(tx, "도화지", "90")?,
        })
    })?;
    Ok((db, staff))
}

#[test]
fn a_big_order_waits_for_the_manager() -> Res<()> {
    let (mut db, staff) = office()?;
    let press = |tx: &mut Tx, order: i64, action: &str| {
        tx.run_action(ORDER, action, &[order], &Vals::new())
    };
    // With tax this is just below the limit.
    let small = db.run(&staff.buyer, |tx| {
        let order = order(tx, staff.shop, &[(staff.paper, "9", "100")])?;
        press(tx, order, "confirm")?;
        assert_eq!(standing(tx, order)?, ["confirmed", "pending", ""]);
        Ok(order)
    })?;
    // And this is all that the buyer may spend alone.
    db.run(&staff.buyer, |tx| {
        let order = order(tx, staff.shop, &[(staff.paper, "1", "909")])?;
        assert_eq!(tx.dec(ORDER, order, "book_total")?, dec("1000"));
        press(tx, order, "confirm")?;
        assert_eq!(standing(tx, order)?, ["confirmed", "pending", ""]);
        Ok(())
    })?;
    let big = db.run(&staff.buyer, |tx| {
        let order = order(tx, staff.shop, &[(staff.paper, "10", "100")])?;
        press(tx, order, "confirm")?;
        assert_eq!(standing(tx, order)?, ["to_approve", "", ""]);
        Ok(order)
    })?;
    // What waits for an answer stays as it was asked.
    for ctx in [&staff.buyer, &staff.boss] {
        let change = |tx: &mut Tx| {
            let line = lines(tx, big)?[0];
            tx.set(LINE, line, "quantity", 11)
        };
        let words = refusal(db.run(ctx, change));
        assert!(words.contains("승인을 기다리"), "{words}");
    }
    denied(db.run(&staff.buyer, |tx| press(tx, big, "approve")));
    db.run(&staff.boss, |tx| {
        press(tx, big, "approve")?;
        assert_eq!(standing(tx, big)?, ["confirmed", "pending", ""]);
        Ok(())
    })?;
    // A little more is only for those who could have ordered it at once.
    let grow = |tx: &mut Tx| {
        let line = lines(tx, small)?[0];
        tx.set(LINE, line, "quantity", 12)
    };
    let words = refusal(db.run(&staff.buyer, grow));
    assert!(words.contains("승인받은 금액"), "{words}");
    db.run(&staff.boss, grow)?;
    db.run(&staff.buyer, |tx| {
        let line = lines(tx, small)?[0];
        tx.set(LINE, line, "quantity", 11)?;
        // An order of the boss needs nobody else.
        Ok(())
    })?;
    db.run(&staff.boss, |tx| {
        let order = order(tx, staff.shop, &[(staff.paper, "100", "100")])?;
        press(tx, order, "confirm")?;
        assert_eq!(standing(tx, order)?, ["confirmed", "pending", ""]);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_refused_order_tells_why() -> Res<()> {
    let (mut db, staff) = office()?;
    let order = db.run(&staff.buyer, |tx| {
        let order = order(tx, staff.shop, &[(staff.paper, "10", "100")])?;
        tx.run_action(ORDER, "confirm", &[order], &Vals::new())?;
        Ok(order)
    })?;
    db.run(&staff.boss, |tx| {
        let words =
            refusal(tx.attempt(|tx| tx.run_action(ORDER, "reject", &[order], &Vals::new())));
        assert!(words.starts_with("'반려하는 사유'"), "{words}");
        let args = vals! { "reason" => "아직 재고가 있습니다" };
        tx.run_action(ORDER, "reject", &[order], &args)?;
        Ok(())
    })?;
    db.run(&staff.buyer, |tx| {
        assert_eq!(standing(tx, order)?, ["cancelled", "", ""]);
        let notes = tx.history(ORDER, order)?;
        let notes = format!("{notes:?}");
        assert!(notes.contains("아직 재고가 있습니다"), "{notes}");
        tx.run_action(ORDER, "reopen", &[order], &Vals::new())?;
        Ok(())
    })
}

#[test]
fn everybody_sees_what_the_work_needs() -> Res<()> {
    let (mut db, staff) = office()?;
    let (order, transfer, bill, line) = db.run(&staff.buyer, |tx| {
        let order = order(tx, staff.shop, &[(staff.paper, "5", "100")])?;
        tx.run_action(ORDER, "confirm", &[order], &Vals::new())?;
        let transfer = expected(tx, order)?[0];
        let line = lines(tx, order)?[0];
        let args = vals! { "ahead" => true, "date" => day("2026-12-23") };
        tx.run_action(ORDER, "bill", &[order], &args)?;
        let bill = tx.links(LINE, line, "bill_item_ids.item_of")?[0];
        // The buyer sees the bill but leaves it to the accountants.
        assert_eq!(tx.dec(MOVE, bill, "untaxed")?, dec("500"));
        assert!(tx.attempt(|tx| tx.set(MOVE, bill, "ref", "1")).is_err());
        Ok((order, transfer, bill, line))
    })?;
    let (own, pay) = db.run(&Ctx::system(), |tx| {
        let vals = vals! { "partner_id" => staff.shop, "invoice_date" => day("2026-12-01") };
        let rent = vals! { "name" => "임차료", "quantity" => 1, "unit_price" => 100 };
        // The vendor asks for the transport on the same bill.
        tx.create(ITEM, rent.clone().set("item_of", bill))?;
        entry::post(tx, &[bill])?;
        let own = app_account::invoice::create(tx, entry::Kind::PurchaseBill, vals, vec![rent])?;
        let mut sides = Vec::new();
        for (code, side) in [("6010", "debit"), ("1020", "credit")] {
            let account = tx.find("account.account", field("code").eq(code))?;
            sides.push(vals! { "account_id" => account, side => 100, "name" => "급여" });
        }
        let pay = entry::create_posted(tx, vals! { "date" => day("2026-12-01") }, sides)?;
        Ok((own, pay))
    })?;
    assert_eq!(
        db.run(&staff.buyer, |tx| tx.dec(MOVE, bill, "untaxed"))?,
        dec("600")
    );
    denied(db.run(&staff.buyer, |tx| tx.dec(MOVE, own, "total")));
    // Entries that have nothing to do with orders, such as wages, are none of a buyer's business.
    denied(db.run(&staff.buyer, |tx| tx.text(MOVE, pay, "name")));
    assert_eq!(db.run(&staff.buyer, |tx| tx.count(MOVE, Domain::All))?, 1);
    denied(db.run(&staff.clerk, |tx| tx.text(ORDER, order, "name")));
    denied(db.run(&staff.keeper, |tx| tx.text(ORDER, order, "name")));
    let moved = db.run(&Ctx::system(), |tx| {
        tx.links("stock.transfer", transfer, "move_ids")
    })?[0];
    let cost = |tx: &mut Tx| tx.dec("stock.move", moved, "unit_cost");
    denied(db.run(&staff.keeper, cost));
    assert_eq!(db.run(&staff.buyer, cost)?, dec("100"));
    db.run(&staff.reader, |tx| {
        assert_eq!(tx.dec(ORDER, order, "total")?, dec("550"));
        assert_eq!(tx.dec(LINE, line, "billed")?, dec("5"));
        Ok(())
    })?;
    denied(db.run(&staff.reader, |tx| tx.set(ORDER, order, "note", "안녕")));
    // The keeper receives what somebody else ordered.
    db.run(&staff.keeper, |tx| {
        tx.run_action("stock.transfer", "complete", &[transfer], &Vals::new())?;
        Ok(())
    })?;
    db.run(&staff.buyer, |tx| {
        assert_eq!(standing(tx, order)?, ["confirmed", "full", "billed"]);
        let made = tx.attempt(|tx| create(tx, &[order], What::Owed, None, ""));
        assert!(refusal(made).contains("적을 것이 없습니다"));
        Ok(())
    })?;
    db.audit()
}

#[test]
fn another_company_is_none_of_our_business() -> Res<()> {
    let (mut db, staff) = office()?;
    let order = db.run(&Ctx::system(), |tx| {
        let currency = tx.xid("base.currency/KRW")?;
        let vals = vals! { "name" => "나래물산", "currency_id" => currency };
        let other = tx.create("res.company", vals)?;
        tx.in_company(Some(other), |tx| {
            let order = order(tx, staff.shop, &[(staff.paper, "5", "100")])?;
            confirm(tx, order)?;
            receive(tx, order, &["5"])?;
            let made = create(tx, &[order], What::Owed, Some(day("2026-12-24")), "")?;
            assert_eq!(tx.link(MOVE, made[0], "company_id")?, Some(other));
            let item = tx.links(MOVE, made[0], "item_ids")?[0];
            tx.set(ITEM, item, "unit_price", 120)?;
            entry::post(tx, &made)?;
            let gap = tx.links(MOVE, made[0], "gap_entry_ids")?[0];
            assert_eq!(tx.link(MOVE, gap, "company_id")?, Some(other));
            Ok(order)
        })
    })?;
    denied(db.run(&staff.buyer, |tx| tx.text(ORDER, order, "name")));
    db.run(&staff.buyer, |tx| {
        assert_eq!(tx.count(ORDER, Domain::All)?, 0);
        assert_eq!(tx.count(LINE, Domain::All)?, 0);
        assert_eq!(tx.count(MOVE, Domain::All)?, 0);
        assert_eq!(tx.count(ITEM, Domain::All)?, 0);
        assert_eq!(
            tx.dec("res.partner", staff.shop, "open_purchases")?,
            dec("0")
        );
        Ok(())
    })?;
    db.audit()
}
