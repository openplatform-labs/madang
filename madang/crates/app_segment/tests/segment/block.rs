//! A company that lets nobody post without a segment, and what has to go on all the same.

use crate::setup::*;
use app_account::entry;
use app_segment::settings::{BLOCK, COMMON, MISSING, SINCE};
use app_stock::value;

fn set(tx: &mut Tx, vals: Vals) -> Res<()> {
    let company = tx.xid("base.company")?;
    let own = tx.find(SETTINGS, field("company_id").eq(company))?.unwrap();
    tx.write(SETTINGS, &[own], vals)
}

pub fn block(tx: &mut Tx) -> Res<()> {
    set(tx, vals! { MISSING => BLOCK })
}

/// Of a category that nobody gave a segment.
fn tape(tx: &mut Tx) -> Res<i64> {
    let other = apart(tx, "기타")?;
    let tape = product(tx, "테이프", "0")?;
    tx.set("product.product", tape, "category_id", other)?;
    Ok(tape)
}

fn line(product: i64) -> Vals {
    vals! { "product_id" => product, "quantity" => 2, "unit_price" => 1000 }
}

#[test]
fn it_needs_a_day_and_a_common_segment() -> Res<()> {
    let (mut db, _) = db()?;
    assert!(refusal(step(&mut db, block)).contains("공통 부문"));
    step(&mut db, firm)?;
    step(&mut db, block)?;
    for name in [COMMON, SINCE] {
        let gone = step(&mut db, |tx| set(tx, vals! { name => Value::Null }));
        assert!(refusal(gone).contains("먼저 정하십시오"), "{name}");
    }
    db.audit()
}

#[test]
fn a_cost_without_a_segment_is_refused_by_name() -> Res<()> {
    let (mut db, _) = db()?;
    let (firm, before, late) = step(&mut db, |tx| {
        let firm = firm(tx)?;
        block(tx)?;
        let before = cost(tx, "6010", 700, None, "2026-11-30")?;
        let late = cost(tx, "6010", 700, None, TODAY)?;
        Ok((firm, before, late))
    })?;
    // Days from before the start go on as they were.
    step(&mut db, |tx| entry::post(tx, &[before]))?;
    let text = refusal(step(&mut db, |tx| entry::post(tx, &[late])));
    assert!(
        text.contains("'비용'(6010") && text.contains("'부문'이 없습니다"),
        "{text}"
    );
    step(&mut db, |tx| {
        assert_eq!(tx.text(MOVE, late, "state")?, "draft");
        let item = counted(tx, late)?[0];
        tx.set(ITEM, item, OF, firm.parts)?;
        entry::post(tx, &[late])?;
        // Back and forth it is asked again.
        tx.run_action(MOVE, "reset", &[late], &Vals::new())?;
        entry::post(tx, &[late])
    })?;
    db.audit()
}

#[test]
fn goods_and_money_go_on() -> Res<()> {
    let (mut db, views) = db()?;
    let (firm, tape, order, old) = step(&mut db, |tx| {
        let firm = firm(tx)?;
        let tape = tape(tx)?;
        let dollar = rate(tx, "USD", "2026-12-01", "1300")?;
        let list = vals! { "name" => "달러", "currency_id" => dollar };
        let list = tx.create("product.pricelist", list)?;
        let start = ordered(tx, firm.shop, &[(tape, "50", "700")])?;
        // Posted while the company only wanted to know, and paid in dollars later.
        let head = vals! { "partner_id" => firm.customer, "pricelist_id" => list };
        rate(tx, "USD", TODAY, "1330")?;
        let sold = sale(tx, head, line(firm.work))?;
        let old = invoice(tx, sold)?;
        tx.set(MOVE, old, "invoice_date", day("2026-12-02"))?;
        entry::post(tx, &[old])?;
        block(tx)?;
        receive(tx, start, &["50"])?;
        let order = sale(tx, vals! { "partner_id" => firm.customer }, line(tape))?;
        deliver(tx, order)?;
        Ok((firm, tape, order, old))
    })?;
    let made = step(&mut db, |tx| invoice(tx, order))?;
    let text = refusal(step(&mut db, |tx| entry::post(tx, &[made])));
    assert!(
        text.contains("테이프") && text.contains("이미 입출고했으면"),
        "{text}"
    );
    // The order can't be changed any more, so the line of the invoice may say it.
    step(&mut db, |tx| {
        let item = tx.links(MOVE, made, "item_ids")?[0];
        tx.set(ITEM, item, OF, firm.parts)?;
        entry::post(tx, &[made])?;
        let gain = field("move_id.is_exchange").eq(true);
        tx.run_action(MOVE, "pay", &[old], &vals! { "date" => day(TODAY) })?;
        assert!(tx.count(ITEM, gain)? > 0);
        // Less money than was asked for, and the rest is given up as a fee of nobody.
        let args = vals! { "date" => day(TODAY), "amount" => dec("2000"), "rest" => "close" };
        tx.run_action(MOVE, "pay", &[made], &args)?;
        let fee = field("move_id.payment_ids")
            .is_set()
            .and(field("account_type").is_in(RESULT));
        assert!(tx.count(ITEM, fee)? > 0);
        let today = tx.today();
        value::revalue(tx, tape, dec("900"), today, "조정")?;
        Ok(())
    })?;
    // What takes back a line of nobody is of nobody, and not asked either.
    step(&mut db, |tx| {
        let old = cost(tx, "6010", 500, None, TODAY)?;
        set(tx, vals! { MISSING => "tell" })?;
        entry::post(tx, &[old])?;
        block(tx)?;
        tx.run_action(MOVE, "reverse", &[old], &vals! { "date" => day(TODAY) })?;
        agrees(tx, &views)?;
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_refund_of_a_line_of_nobody_goes_on() -> Res<()> {
    let (mut db, views) = db()?;
    step(&mut db, |tx| {
        let firm = firm(tx)?;
        let sold = sell(tx, vals! { "partner_id" => firm.customer }, line(firm.work))?;
        let item = counted(tx, sold)?[0];
        assert_eq!(of(tx, ITEM, item)?, None);
        block(tx)?;
        let row = vals! { "id" => item, "quantity" => dec("1") };
        let args = vals! { "date" => day(TODAY), "rows" => vec![Cmd::Create(row)] };
        tx.run_action(MOVE, "reverse", &[sold], &args)?;
        let back = tx.find(ITEM, field("refund_of").eq(item))?.unwrap();
        assert_eq!(tx.text(ITEM, back, "state")?, "posted");
        assert_eq!(of(tx, ITEM, back)?, None);
        crate::income::check(tx, &views, "2026-12-01", "2026-12-31")?;
        Ok(())
    })?;
    db.audit()
}
