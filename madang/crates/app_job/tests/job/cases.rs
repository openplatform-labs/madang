//! What was worked out by hand before the program was run: promised, kept, spent. All in the currency of the company and
//! without tax.

use crate::setup::*;
use app_account::{entry, invoice};
use app_job::OF;
use app_purchase::bill::{What, create};
use app_purchase::order::steps;
use app_stock::{complete, returns};
use mbase::Res;
use mkernel::*;

#[test]
fn a_the_example() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let job = job(tx, "설비 납품")?;
        let stuff = part(tx, job, "자재")?;
        let outside = part(tx, job, "제작 외주")?;
        let install = part(tx, job, "설치")?;
        let rest = part(tx, job, "시운전과 경비")?;
        let shop = vendor(tx, "가온지업")?;
        let (steel, work) = (product(tx, "강판", "0")?, service(tx, "제작")?);
        let order = buy(tx, shop, stuff, &[(steel, "280", "100000")])?;
        receive(tx, order, &["280"])?;
        to_site(tx, stuff, steel, "280")?;
        let order = buy(
            tx,
            shop,
            outside,
            &[(work, "1", "10000000"), (work, "1", "16000000")],
        )?;
        let bill = draft(tx, order, "1", TODAY)?;
        entry::post(tx, &[bill])?;
        let item = vals! {
            "product_id" => work, "name" => "시운전 경비", "quantity" => 1,
            "unit_price" => 1_000_000, OF => rest,
        };
        let head = vals! { "partner_id" => shop, "invoice_date" => day(TODAY) };
        let bill = invoice::create(tx, entry::Kind::PurchaseBill, head, vec![item])?;
        entry::post(tx, &[bill])?;
        assert_eq!(told(tx, stuff)?, ["0", "0", "28000000"]);
        assert_eq!(told(tx, outside)?, ["16000000", "0", "10000000"]);
        assert_eq!(told(tx, install)?, ["0", "0", "0"]);
        assert_eq!(told(tx, rest)?, ["0", "0", "1000000"]);
        let all = field("job_id").eq(job).and(field("is_total").eq(true));
        let all = tx.find(COST, all)?.unwrap();
        assert_eq!(tx.dec(COST, all, "promised")?, dec("16000000"));
        assert_eq!(tx.dec(COST, all, "spent")?, dec("39000000"));
        assert_eq!(tx.dec(COST, all, "known")?, dec("55000000"));
        // The lines behind a number are there to look at.
        let found = tx.links(COST, all, "cost_line_ids")?;
        assert_eq!(tx.sum(ITEM, &found, "balance")?, dec("39000000"));
        assert_eq!(tx.links(COST, all, "order_line_ids")?.len(), 3);
        Ok(())
    })?;
    close(db)
}

#[test]
fn b_a_refund_opens_the_promise_again() -> Res<()> {
    let mut db = db()?;
    let (own, bill) = step(&mut db, |tx| {
        let (own, shop) = setup(tx)?;
        let work = service(tx, "제작")?;
        let order = buy(tx, shop, own, &[(work, "100", "100000")])?;
        let bill = draft(tx, order, "60", TODAY)?;
        entry::post(tx, &[bill])?;
        Ok((own, bill))
    })?;
    step(&mut db, |tx| {
        let item = tx.links(MOVE, bill, "item_ids")?[0];
        let row = Cmd::Create(vals! { "id" => item, "quantity" => 20 });
        let before = tx.search(MOVE, Domain::All)?;
        tx.run_action(
            MOVE,
            "reverse",
            &[bill],
            &vals! { "mode" => "draft", "date" => day(TODAY), "rows" => vec![row] },
        )?;
        let made: Vec<i64> = tx
            .search(MOVE, Domain::All)?
            .into_iter()
            .filter(|id| !before.contains(id))
            .collect();
        let copy = tx.links(MOVE, made[0], "item_ids")?[0];
        assert_eq!(tx.link(ITEM, copy, OF)?, Some(own));
        entry::post(tx, &made)?;
        assert_eq!(told(tx, own)?, ["6000000", "0", "4000000"]);
        Ok(())
    })?;
    close(db)
}

#[test]
fn c_a_draft_changes_nothing() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let (own, shop) = setup(tx)?;
        let work = service(tx, "제작")?;
        let order = buy(tx, shop, own, &[(work, "100", "100000")])?;
        let bill = draft(tx, order, "60", TODAY)?;
        entry::post(tx, &[bill])?;
        draft(tx, order, "30", TODAY)?;
        assert_eq!(told(tx, own)?, ["4000000", "0", "6000000"]);
        // What the line of the order calls billed would have lost 3,000,000.
        let line = lines(tx, order)?[0];
        assert_eq!(tx.dec(LINE, line, "billed")?, dec("90"));
        // Taken back to a draft, the promise stands again.
        tx.run_action(MOVE, "reset", &[bill], &Vals::new())?;
        assert_eq!(told(tx, own)?, ["10000000", "0", "0"]);
        Ok(())
    })?;
    close(db)
}

#[test]
fn d_another_currency() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let (own, shop) = setup(tx)?;
        let work = service(tx, "제작")?;
        let dollar = rate(tx, "USD", "2026-12-01", "1300")?;
        rate(tx, "USD", "2026-12-20", "1350")?;
        let order = order(tx, shop, &[(work, "100", "10")])?;
        tx.write(
            ORDER,
            &[order],
            vals! { "currency_id" => dollar, "date" => day("2026-12-10") },
        )?;
        let line = lines(tx, order)?[0];
        tx.write(LINE, &[line], vals! { OF => own, "unit_price" => 10 })?;
        steps::confirm(tx, order, day("2026-12-10"))?;
        let bill = draft(tx, order, "40", "2026-12-22")?;
        entry::post(tx, &[bill])?;
        assert_eq!(told(tx, own)?, ["780000", "0", "540000"]);
        Ok(())
    })?;
    close(db)
}

#[test]
fn e_an_order_that_is_given_up() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let (own, shop) = setup(tx)?;
        let work = service(tx, "제작")?;
        let order = buy(tx, shop, own, &[(work, "100", "100000")])?;
        assert_eq!(told(tx, own)?, ["10000000", "0", "0"]);
        steps::cancel(tx, order)?;
        assert_eq!(told(tx, own)?, ["0", "0", "0"]);
        Ok(())
    })?;
    close(db)
}

#[test]
fn f_goods_come_go_to_the_site_and_back() -> Res<()> {
    let mut db = db()?;
    let (own, went) = step(&mut db, |tx| {
        let (own, shop) = setup(tx)?;
        let steel = product(tx, "강판", "0")?;
        let order = buy(tx, shop, own, &[(steel, "10", "100000")])?;
        receive(tx, order, &["4"])?;
        assert_eq!(told(tx, own)?, ["600000", "400000", "0"]);
        // I: billing what has come moves nothing. Counted by bills, the 400,000 would be there twice until now.
        let bill = create(tx, &[order], What::Owed, Some(day(TODAY)), "")?;
        entry::post(tx, &bill)?;
        assert_eq!(told(tx, own)?, ["600000", "400000", "0"]);
        let went = to_site(tx, own, steel, "3")?;
        assert_eq!(told(tx, own)?, ["600000", "100000", "300000"]);
        Ok((own, went))
    })?;
    step(&mut db, |tx| {
        let moved = tx.links("stock.transfer", went, "move_ids")?[0];
        let back = returns::create(tx, went, &[(moved, dec("1"))])?;
        let today = tx.today();
        complete::complete(tx, back, today)?;
        assert_eq!(told(tx, own)?, ["600000", "200000", "200000"]);
        Ok(())
    })?;
    close(db)
}

#[test]
fn g_the_bill_is_dearer_than_the_order() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let (own, shop) = setup(tx)?;
        let steel = product(tx, "강판", "0")?;
        let order = buy(tx, shop, own, &[(steel, "10", "100000")])?;
        receive(tx, order, &["10"])?;
        to_site(tx, own, steel, "10")?;
        let bill = draft(tx, order, "10", TODAY)?;
        let item = tx.links(MOVE, bill, "item_ids")?[0];
        tx.set(ITEM, item, "unit_price", 110_000)?;
        entry::post(tx, &[bill])?;
        assert_eq!(told(tx, own)?, ["0", "0", "1100000"]);
        Ok(())
    })?;
    close(db)
}

#[test]
fn h_the_price_is_the_average_of_the_stock() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let (own, shop) = setup(tx)?;
        let steel = product(tx, "강판", "0")?;
        let order = ordered(tx, shop, &[(steel, "10", "50000")])?;
        receive(tx, order, &["10"])?;
        let order = buy(tx, shop, own, &[(steel, "10", "100000")])?;
        receive(tx, order, &["10"])?;
        to_site(tx, own, steel, "10")?;
        assert_eq!(told(tx, own)?, ["0", "0", "750000"]);
        Ok(())
    })?;
    close(db)
}

/// Work for 26,000,000 that is billed by its amount. Neither the draft nor the refund moves a won too much.
#[test]
fn an_amount_is_billed_in_parts() -> Res<()> {
    let mut db = db()?;
    let (own, bill) = step(&mut db, |tx| {
        let (own, shop) = setup(tx)?;
        let vals = vals! { "name" => "제작", "type" => "service", "purchase_basis" => "amount" };
        let work = tx.create("product.product", vals)?;
        let order = buy(tx, shop, own, &[(work, "1", "26000000")])?;
        let line = lines(tx, order)?[0];
        assert_eq!(tx.text(LINE, line, "basis")?, "amount");
        let bill = part_bill(tx, order, 10_000_000)?;
        assert_eq!(told(tx, own)?, ["26000000", "0", "0"]);
        entry::post(tx, &[bill])?;
        assert_eq!(told(tx, own)?, ["16000000", "0", "10000000"]);
        Ok((own, bill))
    })?;
    step(&mut db, |tx| {
        tx.run_action(MOVE, "reverse", &[bill], &vals! { "date" => day(TODAY) })?;
        assert_eq!(told(tx, own)?, ["26000000", "0", "0"]);
        Ok(())
    })?;
    close(db)
}

fn part_bill(tx: &mut Tx, order: i64, amount: i64) -> Res<i64> {
    let bill = create(tx, &[order], What::Owed, Some(day(TODAY)), "")?[0];
    let item = tx.links(MOVE, bill, "item_ids")?[0];
    tx.set(ITEM, item, "unit_price", amount)?;
    Ok(bill)
}

/// Goods may be ordered in boxes and counted in pieces.
#[test]
fn boxes_come_in_pieces() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let (own, shop) = setup(tx)?;
        let steel = product(tx, "볼트", "0")?;
        let dozen = tx.xid("base.unit/dozen")?;
        let order = draft_order(tx, shop, own, &[(steel, "10", "12000")])?;
        let line = lines(tx, order)?[0];
        tx.write(
            LINE,
            &[line],
            vals! { "unit_id" => dozen, "unit_price" => 12_000 },
        )?;
        assert!(confirm(tx, order)?);
        assert_eq!(told(tx, own)?, ["120000", "0", "0"]);
        receive(tx, order, &["4"])?;
        let [promised, kept, spent] = told(tx, own)?;
        let sum = dec(&promised).add(dec(&kept))?;
        assert_eq!((sum, spent.as_str()), (dec("120000"), "0"));
        assert!(["4000", "48000"].contains(&kept.as_str()), "{kept}");
        Ok(())
    })?;
    close(db)
}

/// Goods that are not kept in stock are spent with their bill.
#[test]
fn goods_that_nobody_counts() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let (own, shop) = setup(tx)?;
        let vals = vals! { "name" => "장갑", "is_stocked" => false };
        let gloves = tx.create("product.product", vals)?;
        let order = buy(tx, shop, own, &[(gloves, "10", "1000")])?;
        assert_eq!(told(tx, own)?, ["10000", "0", "0"]);
        receive(tx, order, &["4"])?;
        assert_eq!(told(tx, own)?, ["10000", "0", "0"]);
        let bill = create(tx, &[order], What::Owed, Some(day(TODAY)), "")?;
        entry::post(tx, &bill)?;
        assert_eq!(told(tx, own)?, ["6000", "0", "4000"]);
        Ok(())
    })?;
    close(db)
}

/// An entry by hand, taken back by another one.
#[test]
fn an_entry_and_its_reversal() -> Res<()> {
    let mut db = db()?;
    let (own, made) = step(&mut db, |tx| {
        let (own, _) = setup(tx)?;
        let made = by_hand(tx, own)?;
        entry::post(tx, &[made])?;
        assert_eq!(told(tx, own)?, ["0", "0", "70000"]);
        Ok((own, made))
    })?;
    step(&mut db, |tx| {
        tx.run_action(MOVE, "reverse", &[made], &vals! { "date" => day(TODAY) })?;
        assert_eq!(told(tx, own)?, ["0", "0", "0"]);
        Ok(())
    })?;
    close(db)
}
