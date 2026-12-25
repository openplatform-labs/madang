//! What the vendors bill for, and what of it is theirs to bill.

use crate::setup::*;
use app_account::entry::{self, Kind};
use app_account::invoice;
use app_purchase::bill::{What, create};
use app_purchase::order::steps;
use mbase::Res;
use mkernel::*;

const TODAY: &str = "2026-12-24";

fn bill(tx: &mut Tx, orders: &[i64], what: What) -> Res<Vec<i64>> {
    create(tx, orders, what, Some(day(TODAY)), "7-1")
}

/// Quantity, unit and price of the items, without titles.
fn items(tx: &mut Tx, bill: i64) -> Res<Vec<String>> {
    let mut found = Vec::new();
    for item in tx.links(MOVE, bill, "item_ids")? {
        if tx.text(ITEM, item, "kind")? == "item" {
            found.push(format!(
                "{} {} @ {}",
                tx.dec(ITEM, item, "quantity")?,
                tx.link_label(ITEM, item, "unit_id")?,
                tx.dec(ITEM, item, "unit_price")?,
            ));
        }
    }
    Ok(found)
}

#[test]
fn only_what_came_is_billed() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let order = ordered(tx, shop, &[(paper, "10", "100")])?;
        let words = refusal(tx.attempt(|tx| bill(tx, &[order], What::Owed)));
        assert!(words.contains("청구서에 적을 것이 없습니다"), "{words}");
        receive(tx, order, &["4"])?;
        let first = bill(tx, &[order], What::Owed)?;
        assert_eq!(items(tx, first[0])?, ["4 개 @ 100"]);
        assert_eq!(tx.text(MOVE, first[0], "ref")?, "7-1");
        assert_eq!(tx.link(MOVE, first[0], "purchase_id")?, Some(order));
        // A draft counts, so that nothing is billed twice.
        let line = lines(tx, order)?[0];
        assert_eq!(progress(tx, line)?, ["10", "4", "6", "4", "0"]);
        assert_eq!(standing(tx, order)?, ["confirmed", "partial", ""]);
        receive(tx, order, &["6"])?;
        let second = bill(tx, &[order], What::Owed)?;
        assert_eq!(items(tx, second[0])?, ["6 개 @ 100"]);
        assert_eq!(standing(tx, order)?, ["confirmed", "full", "billed"]);
        tx.run_action(MOVE, "cancel", &first, &Vals::new())?;
        assert_eq!(progress(tx, line)?, ["10", "10", "0", "6", "4"]);
        Ok(())
    })
}

#[test]
fn a_bill_may_come_before_the_goods() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let boxes = product(tx, "상자", "50")?;
        tx.set("product.product", boxes, "purchase_basis", "ordered")?;
        let order = ordered(tx, shop, &[(paper, "10", "100"), (boxes, "3", "60")])?;
        assert_eq!(standing(tx, order)?, ["confirmed", "pending", "to_bill"]);
        assert_eq!(tx.dec(ORDER, order, "to_bill")?, dec("198"));
        let made = bill(tx, &[order], What::Ordered)?;
        assert_eq!(items(tx, made[0])?, ["10 개 @ 100", "3 개 @ 60"]);
        entry::post(tx, &made)?;
        let line = lines(tx, order)?[0];
        assert_eq!(progress(tx, line)?, ["10", "0", "10", "10", "-10"]);
        receive(tx, order, &["10", "3"])?;
        assert_eq!(standing(tx, order)?, ["confirmed", "full", "billed"]);
        Ok(())
    })
}

#[test]
fn orders_share_a_bill_if_vendor_and_currency_agree() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let other = vendor(tx, "나래상사")?;
        let dollar = rate(tx, "USD", "2026-12-01", "1400")?;
        let paper = product(tx, "도화지", "90")?;
        let mut orders = Vec::new();
        for (partner, currency) in [
            (shop, None),
            (shop, None),
            (other, None),
            (shop, Some(dollar)),
        ] {
            let order = order(tx, partner, &[(paper, "2", "100")])?;
            if let Some(currency) = currency {
                tx.set(ORDER, order, "currency_id", currency)?;
            }
            confirm(tx, order)?;
            receive(tx, order, &["2"])?;
            orders.push(order);
        }
        let made = bill(tx, &orders, What::Owed)?;
        assert_eq!(made.len(), 3);
        // Each order has a title of its own.
        assert_eq!(tx.links(MOVE, made[0], "item_ids")?.len(), 4);
        let names = [
            tx.text(ORDER, orders[0], "name")?,
            tx.text(ORDER, orders[1], "name")?,
        ];
        assert_eq!(tx.text(MOVE, made[0], "origin")?, names.join(", "));
        assert_eq!(tx.link(MOVE, made[1], "currency_id")?, Some(dollar));
        assert_eq!(tx.links(MOVE, made[2], "item_ids")?.len(), 1);
        Ok(())
    })
}

#[test]
fn too_much_on_a_bill_comes_back_as_a_refund() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let order = ordered(tx, shop, &[(paper, "10", "100")])?;
        let came = receive(tx, order, &["10"])?;
        let first = bill(tx, &[order], What::Owed)?;
        entry::post(tx, &first)?;
        send_back(tx, came, "3")?;
        let line = lines(tx, order)?[0];
        assert_eq!(progress(tx, line)?, ["10", "7", "0", "10", "-3"]);
        assert_eq!(standing(tx, order)?, ["confirmed", "full", "refund"]);
        // What the refund will say, with tax.
        assert_eq!(tx.dec(ORDER, order, "to_bill")?, dec("-330"));
        let refund = bill(tx, &[order], What::Owed)?;
        assert_eq!(tx.dec(entry::MODEL, refund[0], "total")?, dec("330"));
        assert_eq!(Kind::of(tx, refund[0])?, Kind::PurchaseRefund);
        assert_eq!(items(tx, refund[0])?, ["3 개 @ 100"]);
        assert_eq!(progress(tx, line)?, ["10", "7", "0", "7", "0"]);
        entry::post(tx, &refund)?;
        assert_eq!(standing(tx, order)?, ["confirmed", "full", "billed"]);
        let words = refusal(tx.attempt(|tx| steps::cancel(tx, order)));
        assert!(words.contains("이미 받은"), "{words}");
        Ok(())
    })
}

#[test]
fn a_part_of_a_dozen_is_billed_in_pieces() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let pen = product(tx, "연필", "30")?;
        let dozen = tx.xid("base.unit/dozen")?;
        let order = order(tx, shop, &[(pen, "2", "480")])?;
        let line = lines(tx, order)?[0];
        let vals = vals! { "unit_id" => dozen, "unit_price" => 480 };
        tx.write(LINE, &[line], vals)?;
        confirm(tx, order)?;
        receive(tx, order, &["7"])?;
        assert_eq!(progress(tx, line)?[1], "0.583333");
        let made = bill(tx, &[order], What::Owed)?;
        assert_eq!(items(tx, made[0])?, ["7 개 @ 40"]);
        assert_eq!(tx.dec(LINE, line, "owed")?, dec("0"));
        assert_eq!(tx.text(MOVE, made[0], "purchase_gaps")?, "");
        receive(tx, order, &["17"])?;
        let made = bill(tx, &[order], What::Owed)?;
        assert_eq!(items(tx, made[0])?, ["17 개 @ 40"]);
        assert_eq!(standing(tx, order)?, ["confirmed", "full", "billed"]);
        Ok(())
    })
}

#[test]
fn a_bill_says_where_it_differs() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let order = ordered(tx, shop, &[(paper, "10", "100")])?;
        receive(tx, order, &["10"])?;
        let made = bill(tx, &[order], What::Owed)?;
        assert_eq!(tx.text(MOVE, made[0], "purchase_gaps")?, "");
        let item = tx.links(MOVE, made[0], "item_ids")?[0];
        let vals = vals! { "quantity" => 12, "unit_price" => 104 };
        tx.write(ITEM, &[item], vals)?;
        let gaps = tx.text(MOVE, made[0], "purchase_gaps")?;
        assert!(gaps.contains("단가 100 → 104"), "{gaps}");
        assert!(gaps.contains("10 → 12 개"), "{gaps}");
        // It is told, not forbidden.
        entry::post(tx, &made)
    })
}

#[test]
fn a_bill_that_was_there_first_takes_the_order() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let pen = product(tx, "연필", "30")?;
        let order = ordered(tx, shop, &[(paper, "10", "100"), (pen, "5", "40")])?;
        receive(tx, order, &["10", "5"])?;
        let vals = vals! { "partner_id" => shop, "invoice_date" => day(TODAY) };
        let fee = vals! { "name" => "운송비", "quantity" => 1, "unit_price" => 3000 };
        let own = invoice::create(tx, Kind::PurchaseBill, vals, vec![fee])?;
        let both = lines(tx, order)?;
        let rows = vec![
            Cmd::Create(vals! { "id" => both[0], "quantity" => 10 }),
            Cmd::Create(vals! { "id" => both[1], "quantity" => 0 }),
        ];
        tx.run_action(
            MOVE,
            "take_orders",
            &[own],
            &vals! { "lines" => rows.clone() },
        )?;
        assert_eq!(items(tx, own)?.len(), 2);
        assert_eq!(
            tx.text(MOVE, own, "origin")?,
            tx.text(ORDER, order, "name")?
        );
        assert_eq!(progress(tx, both[0])?[4], "0");
        assert_eq!(progress(tx, both[1])?[4], "5");
        // The same line can't be taken twice.
        let again =
            tx.attempt(|tx| tx.run_action(MOVE, "take_orders", &[own], &vals! { "lines" => rows }));
        assert!(refusal(again).contains("바뀐 품목"));
        Ok(())
    })
}

#[test]
fn an_order_that_is_given_up_leaves_the_drafts() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "모의인쇄")?;
        let vals = vals! { "name" => "인쇄", "type" => "service" };
        let print = tx.create("product.product", vals)?;
        let first = ordered(tx, shop, &[(print, "2", "50000")])?;
        let second = ordered(tx, shop, &[(print, "1", "50000")])?;
        let both = bill(tx, &[first, second], What::Owed)?;
        let alone = ordered(tx, shop, &[(print, "3", "50000")])?;
        let own = bill(tx, &[alone], What::Owed)?;
        steps::cancel(tx, first)?;
        assert_eq!(items(tx, both[0])?, ["1 개 @ 50000"]);
        steps::cancel(tx, alone)?;
        assert_eq!(tx.text(MOVE, own[0], "state")?, "cancelled");
        entry::post(tx, &both)?;
        let words = refusal(tx.attempt(|tx| steps::cancel(tx, second)));
        assert!(words.contains("환불하십시오"), "{words}");
        tx.run_action(MOVE, "reverse", &both, &vals! { "date" => day(TODAY) })?;
        steps::cancel(tx, second)
    })
}

/// Taxes of another country are none of ours, unless somebody says so.
#[test]
fn a_vendor_abroad_bills_no_tax() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "Moon Paper")?;
        let country = tx.xid("base.country/US")?;
        tx.set("res.partner", shop, "country_id", country)?;
        let paper = product(tx, "도화지", "90")?;
        let pen = product(tx, "연필", "30")?;
        let order = order(tx, shop, &[(paper, "10", "100"), (pen, "10", "50")])?;
        assert_eq!(tx.dec(ORDER, order, "total")?, dec("1500"));
        let lines = lines(tx, order)?;
        assert!(tx.links(LINE, lines[0], "tax_ids")?.is_empty());
        let vat = tx.xid("account.tax/purchase_standard")?;
        tx.set(LINE, lines[1], "tax_ids", vec![vat])?;
        tx.set(LINE, lines[1], "quantity", 20)?;
        assert_eq!(tx.dec(ORDER, order, "total")?, dec("2100"));
        confirm(tx, order)?;
        receive(tx, order, &["10", "20"])?;
        let made = bill(tx, &[order], What::Owed)?;
        assert_eq!(tx.dec(MOVE, made[0], "total")?, dec("2100"));
        Ok(())
    })
}

/// What the order has got back can't be claimed once more from the bill.
#[test]
fn a_refund_of_the_order_counts_on_its_bill() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let order = ordered(tx, shop, &[(paper, "10", "100")])?;
        let came = receive(tx, order, &["10"])?;
        let first = bill(tx, &[order], What::Owed)?;
        entry::post(tx, &first)?;
        send_back(tx, came, "3")?;
        let refund = bill(tx, &[order], What::Owed)?;
        assert_eq!(invoice::refundable(tx, first[0])?[0].1, dec("7"));
        entry::post(tx, &refund)?;
        tx.run_action(MOVE, "reverse", &first, &vals! { "mode" => "now" })?;
        let line = lines(tx, order)?[0];
        assert_eq!(progress(tx, line)?, ["10", "7", "0", "0", "7"]);
        Ok(())
    })
}
