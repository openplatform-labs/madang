//! From the request to the goods.

use crate::setup::*;
use app_purchase::order::steps;
use mbase::{Date, Dec, Res};
use mkernel::*;

#[test]
fn an_order_brings_a_receipt_with_the_cost() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let order = order(tx, shop, &[(paper, "10", "100")])?;
        assert_eq!(standing(tx, order)?, ["draft", "", ""]);
        assert!(!tx.flag("res.partner", shop, "is_vendor")?);
        assert!(confirm(tx, order)?);
        assert_eq!(standing(tx, order)?, ["confirmed", "pending", ""]);
        assert!(tx.flag("res.partner", shop, "is_vendor")?);
        let line = lines(tx, order)?[0];
        assert_eq!(progress(tx, line)?, ["10", "0", "10", "0", "0"]);
        receive(tx, order, &["4"])?;
        assert_eq!(standing(tx, order)?, ["confirmed", "partial", "to_bill"]);
        assert_eq!(progress(tx, line)?, ["10", "4", "6", "0", "4"]);
        assert_eq!(tx.dec("product.product", paper, "cost")?, dec("100"));
        receive(tx, order, &["6"])?;
        assert_eq!(standing(tx, order)?, ["confirmed", "full", "to_bill"]);
        assert_eq!(tx.dec(ORDER, order, "to_bill")?, dec("1100"));
        let words = refusal(tx.attempt(|tx| steps::cancel(tx, order)));
        assert!(words.contains("이미 받은 물건"), "{words}");
        Ok(())
    })
}

/// Price and discount of a line.
fn price(tx: &mut Tx, line: i64) -> Res<[Dec; 2]> {
    Ok([
        tx.dec(LINE, line, "unit_price")?,
        tx.dec(LINE, line, "discount")?,
    ])
}

#[test]
fn a_line_starts_with_what_the_vendor_asks() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        offer(tx, shop, paper, "5", "80")?;
        let many = offer(tx, shop, paper, "50", "70")?;
        let vals = vals! { "discount" => 10, "vendor_code" => "GP-7", "delay_days" => 9 };
        tx.write("product.supplierinfo", &[many], vals)?;
        let order = tx.create(ORDER, vals! { "partner_id" => shop })?;
        let vals = vals! { "order_id" => order, "product_id" => paper, "quantity" => 5 };
        let line = tx.create(LINE, vals)?;
        assert_eq!(price(tx, line)?, [dec("80"), dec("0")]);
        tx.set(LINE, line, "quantity", 50)?;
        assert_eq!(price(tx, line)?, [dec("70"), dec("10")]);
        assert_eq!(tx.dec(LINE, line, "untaxed")?, dec("3150"));
        assert_eq!(tx.date(ORDER, order, "expected")?, Some(day("2027-01-02")));
        // What somebody has agreed on by telephone stays, until the vendor has another price for so many.
        tx.set(LINE, line, "unit_price", 66)?;
        tx.set(LINE, line, "quantity", 60)?;
        assert_eq!(price(tx, line)?, [dec("66"), dec("10")]);
        // Less than the vendor sells at once still has the price for the least of it.
        tx.set(LINE, line, "quantity", 2)?;
        assert_eq!(price(tx, line)?, [dec("80"), dec("0")]);
        Ok(())
    })
}

#[test]
fn units_and_currencies_are_converted() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "Moon Paper")?;
        let dollar = rate(tx, "USD", "2026-12-01", "1400")?;
        let pen = product(tx, "연필", "140")?;
        // Without a price of the vendor, it is what the product costs us.
        tx.set("res.partner", shop, "purchase_currency_id", dollar)?;
        let order = tx.create(ORDER, vals! { "partner_id" => shop })?;
        assert_eq!(tx.link(ORDER, order, "currency_id")?, Some(dollar));
        let dozen = tx.xid("base.unit/dozen")?;
        let vals = vals! {
            "order_id" => order, "product_id" => pen, "quantity" => 3, "unit_id" => dozen,
        };
        let line = tx.create(LINE, vals)?;
        assert_eq!(tx.dec(LINE, line, "unit_price")?, dec("1.2"));
        assert_eq!(tx.dec(LINE, line, "needed")?, dec("36"));
        assert_eq!(tx.dec(ORDER, order, "untaxed")?, dec("3.6"));
        assert_eq!(tx.dec(ORDER, order, "book_untaxed")?, dec("5040"));
        confirm(tx, order)?;
        // Another rate doesn't change an order that is given.
        rate(tx, "USD", "2026-12-24", "1500")?;
        assert_eq!(tx.dec(ORDER, order, "rate")?, dec("1400"));
        receive(tx, order, &["36"])?;
        assert_eq!(tx.dec("product.product", pen, "cost")?, dec("140"));
        // The next order starts with the price of this one.
        let next = tx.create(ORDER, vals! { "partner_id" => shop })?;
        let vals = vals! { "order_id" => next, "product_id" => pen };
        let line = tx.create(LINE, vals)?;
        assert_eq!(tx.link(LINE, line, "unit_id")?, Some(dozen));
        assert_eq!(tx.dec(LINE, line, "unit_price")?, dec("1.2"));
        Ok(())
    })
}

#[test]
fn a_given_order_can_grow_and_shrink() -> Res<()> {
    let first = |tx: &mut Tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let pen = product(tx, "연필", "30")?;
        let order = ordered(tx, shop, &[(paper, "10", "100")])?;
        Ok((order, paper, pen))
    };
    run_twice(first, |tx, (order, paper, pen)| {
        let line = lines(tx, order)?[0];
        receive(tx, order, &["4"])?;
        tx.set(LINE, line, "quantity", 15)?;
        assert_eq!(progress(tx, line)?, ["15", "4", "11", "0", "4"]);
        // The rest has the new price, what is here keeps its own.
        tx.set(LINE, line, "unit_price", 130)?;
        let open = expected(tx, order)?;
        assert_eq!(open.len(), 1);
        let moves = tx.links("stock.transfer", open[0], "move_ids")?;
        assert_eq!(tx.dec("stock.move", moves[0], "unit_cost")?, dec("130"));
        assert_eq!(tx.dec("product.product", paper, "cost")?, dec("100"));
        // Another line is expected at once, with what is still to come.
        let vals = vals! { "order_id" => order, "product_id" => pen, "quantity" => 2 };
        let other = tx.create(LINE, vals)?;
        assert_eq!(progress(tx, other)?, ["2", "0", "2", "0", "0"]);
        assert_eq!(expected(tx, order)?, open);
        assert_eq!(tx.links("stock.transfer", open[0], "move_ids")?.len(), 2);
        tx.set(LINE, line, "quantity", 4)?;
        assert_eq!(progress(tx, line)?, ["4", "4", "0", "0", "4"]);
        for (name, value) in [
            ("quantity", Value::from(3)),
            ("quantity", Value::from(-1)),
            ("product_id", Value::Ref(pen)),
            ("unit_id", Value::Ref(tx.xid("base.unit/dozen")?)),
            ("discount", Value::from(101)),
        ] {
            let words = refusal(tx.attempt(|tx| tx.set(LINE, line, name, value.clone())));
            assert!(!words.starts_with("not refused"), "{name}: {words}");
        }
        assert!(tx.attempt(|tx| tx.delete(LINE, &[other])).is_err());
        tx.set(LINE, other, "quantity", 0)?;
        assert_eq!(standing(tx, order)?, ["confirmed", "full", "to_bill"]);
        for (name, value) in [("partner_id", vendor(tx, "나래")?), ("warehouse_id", 0)] {
            let value = if value == 0 {
                Value::Null
            } else {
                Value::Ref(value)
            };
            assert!(tx.attempt(|tx| tx.set(ORDER, order, name, value)).is_err());
        }
        Ok(())
    })
}

#[test]
fn a_new_date_reaches_the_warehouse() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let order = ordered(tx, shop, &[(paper, "10", "100")])?;
        let open = expected(tx, order)?[0];
        assert_eq!(tx.date(ORDER, order, "due")?, Some(tx.today()));
        tx.set(ORDER, order, "due", day("2027-02-01"))?;
        assert_eq!(
            tx.date("stock.transfer", open, "date")?,
            Some(day("2027-02-01"))
        );
        let words = refusal(tx.attempt(|tx| tx.set(ORDER, order, "due", day("2026-12-01"))));
        assert!(words.starts_with("'납기'"), "{words}");
        Ok(())
    })
}

#[test]
fn a_day_is_awaited_until_everything_is_there() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let pen = product(tx, "연필", "5")?;
        let order = ordered(tx, shop, &[(paper, "10", "100"), (pen, "5", "7")])?;
        let today = Some(tx.today());
        let lines = lines(tx, order)?;
        let awaited = |tx: &mut Tx| -> Res<[Option<Date>; 3]> {
            Ok([
                tx.date(ORDER, order, "awaited")?,
                tx.date(LINE, lines[0], "awaited")?,
                tx.date(LINE, lines[1], "awaited")?,
            ])
        };
        assert_eq!(awaited(tx)?, [today, today, today]);
        receive(tx, order, &["10", "2"])?;
        assert_eq!(awaited(tx)?, [today, None, today]);
        receive(tx, order, &["3"])?;
        assert_eq!(awaited(tx)?, [None, None, None]);
        assert_eq!(tx.date(ORDER, order, "expected")?, today);
        Ok(())
    })
}

#[test]
fn what_does_not_come_any_more() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let order = ordered(tx, shop, &[(paper, "10", "100")])?;
        receive(tx, order, &["4"])?;
        steps::stop(tx, order)?;
        let line = lines(tx, order)?[0];
        assert!(expected(tx, order)?.is_empty());
        assert_eq!(progress(tx, line)?, ["4", "4", "0", "0", "4"]);
        assert_eq!(standing(tx, order)?, ["confirmed", "full", "to_bill"]);
        assert_eq!(tx.dec(ORDER, order, "untaxed")?, dec("400"));
        Ok(())
    })
}

#[test]
fn an_order_can_be_given_up_and_taken_up_again() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let order = ordered(tx, shop, &[(paper, "10", "100")])?;
        assert!(tx.attempt(|tx| tx.delete(ORDER, &[order])).is_err());
        steps::cancel(tx, order)?;
        assert_eq!(standing(tx, order)?, ["cancelled", "", ""]);
        assert!(expected(tx, order)?.is_empty());
        let line = lines(tx, order)?[0];
        let words = refusal(tx.attempt(|tx| tx.set(LINE, line, "quantity", 3)));
        assert!(words.contains("취소한 발주"), "{words}");
        steps::reopen(tx, order)?;
        assert_eq!(tx.date(ORDER, order, "ordered_date")?, None);
        tx.set(LINE, line, "quantity", 3)?;
        confirm(tx, order)?;
        assert_eq!(progress(tx, line)?, ["3", "0", "3", "0", "0"]);
        // After everything has gone back, nothing is left to keep.
        let transfer = receive(tx, order, &["3"])?;
        send_back(tx, transfer, "3")?;
        steps::cancel(tx, order)?;
        let words = refusal(tx.attempt(|tx| steps::reopen(tx, order)));
        assert!(words.contains("복사해서"), "{words}");
        let copy = tx.copy(ORDER, order, Vals::new())?;
        assert_eq!(standing(tx, copy)?, ["draft", "", ""]);
        assert_eq!(tx.links(ORDER, copy, "line_ids")?.len(), 1);
        tx.delete(ORDER, &[copy])
    })
}

#[test]
fn nothing_is_ordered_without_goods() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let empty = order(tx, shop, &[])?;
        let words = refusal(tx.attempt(|tx| confirm(tx, empty)));
        assert!(words.contains("품목이 없습니다"), "{words}");
        let vals = vals! { "order_id" => empty, "kind" => "note", "name" => "빨리 부탁드립니다" };
        tx.create(LINE, vals)?;
        assert!(tx.attempt(|tx| confirm(tx, empty)).is_err());
        let zero = order(tx, shop, &[(paper, "0", "100")])?;
        let words = refusal(tx.attempt(|tx| confirm(tx, zero)));
        assert!(words.starts_with("'수량'"), "{words}");
        Ok(())
    })
}

#[test]
fn services_come_without_a_receipt() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "모의인쇄")?;
        let vals = vals! { "name" => "인쇄", "type" => "service" };
        let print = tx.create("product.product", vals)?;
        let order = ordered(tx, shop, &[(print, "2", "50000")])?;
        assert!(expected(tx, order)?.is_empty());
        assert_eq!(standing(tx, order)?, ["confirmed", "", "to_bill"]);
        let line = lines(tx, order)?[0];
        assert_eq!(progress(tx, line)?, ["2", "0", "0", "0", "2"]);
        steps::stop(tx, order)?;
        assert_eq!(tx.dec(LINE, line, "quantity")?, dec("2"));
        let words = refusal(tx.attempt(|tx| tx.delete(LINE, &[line])));
        assert!(words.contains("지울 수 없습니다"), "{words}");
        Ok(())
    })
}

#[test]
fn a_line_stays_in_its_order() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let first = order(tx, shop, &[(paper, "10", "100")])?;
        let second = order(tx, shop, &[(paper, "1", "100")])?;
        confirm(tx, first)?;
        receive(tx, first, &["4"])?;
        let line = lines(tx, first)?[0];
        let words = refusal(tx.attempt(|tx| tx.set(LINE, line, "order_id", second)));
        assert_eq!(
            words,
            "품목을 다른 발주로 옮길 수 없습니다. 지우고 새로 더하십시오."
        );
        Ok(())
    })
}
