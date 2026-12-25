//! What may be changed when, and what follows from it.

use crate::setup::*;
use app_account::entry;
use app_sale::{billing, line, order};
use app_stock::transfer;
use mbase::{Dec, Res};
use mkernel::*;
use std::fmt::Debug;

fn assert_refused<T: Debug>(result: Res<T>, words: &str) {
    let text = refusal(result);
    assert!(text.contains(words), "{text}");
}

struct Running {
    shop: Shop,
    customer: i64,
    boxes: i64,
    id: i64,
}

/// Ten boxes that are ordered, of twenty that are there.
fn running() -> Res<Running> {
    let mut shop = Shop::new()?;
    let (customer, boxes) = shop.system(|tx| {
        Ok((
            partner(tx, "모의상사")?,
            goods(tx, "포장 상자", "1000", 20)?,
        ))
    })?;
    let ann = shop.people.ann;
    let id = shop.as_user(ann, |tx| sell(tx, customer, &[(boxes, 10)]))?;
    Ok(Running {
        shop,
        customer,
        boxes,
        id,
    })
}

fn invoices(tx: &mut Tx, id: i64) -> Res<Vec<i64>> {
    tx.search(entry::MODEL, field("sale_order_ids").eq(id))
}

/// What is planned for the first line on all open deliveries.
fn planned(tx: &mut Tx, id: i64) -> Res<Dec> {
    let own = line_of(tx, id, 0)?;
    tx.dec(line::MODEL, own, "planned")
}

#[test]
fn deliveries_follow_the_quantity_but_never_twice() -> Res<()> {
    let Running { mut shop, id, .. } = running()?;
    let ann = shop.people.ann;
    let own = shop.system(|tx| line_of(tx, id, 0))?;
    for quantity in [15, 15, 8] {
        shop.as_user(ann, |tx| tx.set(line::MODEL, own, "quantity", quantity))?;
        shop.system(|tx| {
            assert_eq!(planned(tx, id)?, Dec::from(quantity));
            assert_eq!(open_deliveries(tx, id)?.len(), 1);
            Ok(())
        })?;
    }
    shop.system(|tx| ship(tx, id, &[5]))?;
    shop.as_user(ann, |tx| {
        tx.set(line::MODEL, own, "quantity", 6)?;
        let less = tx.attempt(|tx| tx.set(line::MODEL, own, "quantity", 4));
        assert_refused(less, "이미 5을(를) 보냈습니다");
        tx.set(line::MODEL, own, "quantity", 5)
    })?;
    shop.system(|tx| {
        assert_eq!(planned(tx, id)?, Dec::ZERO);
        assert!(open_deliveries(tx, id)?.is_empty());
        assert_eq!(tx.text(order::MODEL, id, "delivery_state")?, "full");
        Ok(())
    })?;
    shop.end()
}

#[test]
fn a_cancelled_delivery_is_planned_again_only_when_asked() -> Res<()> {
    let Running { mut shop, id, .. } = running()?;
    shop.system(|tx| {
        let open = open_deliveries(tx, id)?;
        tx.run_action(transfer::MODEL, "cancel", &open, &vals! {})?;
        Ok(())
    })?;
    let ann = shop.people.ann;
    shop.as_user(ann, |tx| {
        assert!(tx.flag(order::MODEL, id, "has_missing")?);
        let own = line_of(tx, id, 0)?;
        assert_eq!(tx.dec(line::MODEL, own, "missing")?, Dec::from(10));
        press(tx, id, "replan")?;
        assert!(!tx.flag(order::MODEL, id, "has_missing")?);
        assert_eq!(planned(tx, id)?, Dec::from(10));
        Ok(())
    })?;
    shop.end()
}

#[test]
fn a_new_date_moves_what_is_still_to_go() -> Res<()> {
    let Running { mut shop, id, .. } = running()?;
    shop.system(|tx| ship(tx, id, &[4]))?;
    let ann = shop.people.ann;
    shop.as_user(ann, |tx| {
        tx.set(order::MODEL, id, "ship_date", day("2027-01-15"))
    })?;
    shop.system(|tx| {
        let mut dates = Vec::new();
        for own in tx.links(order::MODEL, id, "transfer_ids")? {
            dates.push(tx.date(transfer::MODEL, own, "date")?);
        }
        dates.sort();
        assert_eq!(
            dates,
            vec![Some(day("2026-12-24")), Some(day("2027-01-15"))]
        );
        Ok(())
    })?;
    shop.end()
}

#[test]
fn what_has_gone_out_or_is_posted_must_come_back_before_a_cancellation() -> Res<()> {
    let Running { mut shop, id, .. } = running()?;
    shop.system(|tx| ship(tx, id, &[4]))?;
    let made = shop.system(|tx| {
        assert_refused(tx.attempt(|tx| order::cancel(tx, id)), "이미 나간 물건");
        let own = line_of(tx, id, 0)?;
        bill(tx, id)?;
        bring_back(tx, own, 4)?;
        Ok(own)
    })?;
    shop.system(|tx| {
        assert_eq!(tx.dec(line::MODEL, made, "to_invoice")?, Dec::from(-4));
        assert_refused(tx.attempt(|tx| order::cancel(tx, id)), "전기한 송장");
        bill(tx, id)?;
        order::cancel(tx, id)?;
        assert_eq!(tx.text(order::MODEL, id, "state")?, "cancelled");
        assert!(open_deliveries(tx, id)?.is_empty());
        Ok(())
    })?;
    shop.end()
}

#[test]
fn a_cancelled_order_drops_its_drafts_and_starts_again() -> Res<()> {
    let mut shop = Shop::new()?;
    let ann = shop.people.ann;
    let (customer, help) =
        shop.system(|tx| Ok((partner(tx, "모의상사")?, service(tx, "상담", "10000")?)))?;
    let id = shop.as_user(ann, |tx| {
        let id = sell(tx, customer, &[(help, 1)])?;
        press(tx, id, "invoice")?;
        Ok(id)
    })?;
    shop.as_user(ann, |tx| press(tx, id, "cancel"))?;
    shop.system(|tx| {
        let made = invoices(tx, id)?;
        assert_eq!(made.len(), 1);
        assert_eq!(tx.text(entry::MODEL, made[0], "state")?, "cancelled");
        tx.set("product.product", help, "list_price", 99_999)
    })?;
    shop.as_user(ann, |tx| {
        let own = line_of(tx, id, 0)?;
        let late = tx.attempt(|tx| tx.set(line::MODEL, own, "quantity", 2));
        assert_refused(late, "취소한 주문의 품목");
        press(tx, id, "reset")?;
        assert_eq!(tx.dec(line::MODEL, own, "unit_price")?, dec("10000"));
        press(tx, id, "confirm")?;
        assert_eq!(standing(tx, id)?, four("none", "due", "0", "11000"));
        Ok(())
    })?;
    shop.end()
}

#[test]
fn an_agreed_order_keeps_its_terms_and_lines() -> Res<()> {
    let Running {
        mut shop,
        id,
        customer,
        boxes,
    } = running()?;
    let ann = shop.people.ann;
    let other = shop.system(|tx| partner(tx, "다른상사"))?;
    shop.as_user(ann, |tx| {
        let moved = tx.attempt(|tx| tx.set(order::MODEL, id, "partner_id", other));
        assert_refused(moved, "바꿀 수 없습니다");
        let own = line_of(tx, id, 0)?;
        let gone = tx.attempt(|tx| tx.delete(line::MODEL, &[own]));
        assert!(gone.is_err());
        // A line that comes later is planned like the first ones, and a note can go again.
        let more = vals! { "order_id" => id, "product_id" => boxes, "quantity" => 3 };
        tx.create(line::MODEL, more)?;
        let note = vals! { "order_id" => id, "kind" => "note", "name" => "문 앞에 둡니다." };
        let note = tx.create(line::MODEL, note)?;
        tx.delete(line::MODEL, &[note])
    })?;
    shop.system(|tx| {
        let open = open_deliveries(tx, id)?;
        assert_eq!(open.len(), 1);
        assert_eq!(tx.links(transfer::MODEL, open[0], "move_ids")?.len(), 2);
        Ok(())
    })?;
    shop.as_user(ann, |tx| {
        press(tx, id, "lock")?;
        let own = line_of(tx, id, 0)?;
        let late = tx.attempt(|tx| tx.set(line::MODEL, own, "quantity", 11));
        assert_refused(late, "잠근 주문");
        // Else anybody could cancel it, write it anew and have it open again.
        let gone = tx.attempt(|tx| press(tx, id, "cancel"));
        assert_refused(gone, "먼저 잠금을 푸십시오");
        assert!(tx.attempt(|tx| press(tx, id, "unlock")).is_err());
        Ok(())
    })?;
    let boss = shop.people.boss;
    shop.as_user(boss, |tx| {
        let gone = tx.attempt(|tx| tx.delete(order::MODEL, &[id]));
        assert_refused(gone, "삭제할 수 없습니다");
        let draft = quote(tx, customer, &[(boxes, 1)])?;
        tx.delete(order::MODEL, &[draft])?;
        press(tx, id, "unlock")?;
        let own = line_of(tx, id, 0)?;
        tx.set(line::MODEL, own, "quantity", 11)
    })?;
    shop.end()
}

#[test]
fn a_closed_order_is_not_invoiced_until_it_is_opened_again() -> Res<()> {
    let Running { mut shop, id, .. } = running()?;
    let ann = shop.people.ann;
    shop.system(|tx| ship(tx, id, &[10]))?;
    shop.as_user(ann, |tx| {
        press(tx, id, "finish")?;
        assert_eq!(tx.text(order::MODEL, id, "invoice_state")?, "closed");
        let bill = billing::due(tx, id)?;
        assert_refused(
            tx.attempt(|tx| billing::create(tx, &[bill])),
            "마감했습니다",
        );
        press(tx, id, "reopen")?;
        assert_eq!(standing(tx, id)?, four("full", "due", "0", "11000"));
        Ok(())
    })?;
    shop.end()
}

#[test]
fn a_quotation_needs_something_to_sell_and_sensible_dates() -> Res<()> {
    let mut shop = Shop::new()?;
    let ann = shop.people.ann;
    let (customer, boxes) =
        shop.system(|tx| Ok((partner(tx, "모의상사")?, goods(tx, "포장 상자", "1000", 0)?)))?;
    shop.as_user(ann, |tx| {
        let empty = quote(tx, customer, &[(boxes, 0)])?;
        assert_refused(
            tx.attempt(|tx| order::confirm(tx, empty)),
            "품목을 하나 이상",
        );
        assert_refused(tx.attempt(|tx| order::send(tx, empty)), "품목을 하나 이상");
        // Thirty days, if the company says nothing else.
        let until = tx.date(order::MODEL, empty, "valid_until")?;
        assert_eq!(until, Some(day("2027-01-23")));
        let early = tx.attempt(|tx| tx.set(order::MODEL, empty, "valid_until", day("2026-12-23")));
        assert_refused(early, "견적일보다 빠를 수 없습니다");
        let own = line_of(tx, empty, 0)?;
        for (name, value, words) in [
            ("quantity", dec("-1"), "0 이상"),
            ("quantity", dec("1.5"), "1 개 단위로"),
            ("discount", dec("100.5"), "0부터 100까지"),
        ] {
            let tried = tx.attempt(|tx| tx.set(line::MODEL, own, name, value));
            assert_refused(tried, words);
        }
        Ok(())
    })?;
    shop.system(|tx| {
        let company = tx.xid("base.company")?;
        tx.set("res.company", company, "quotation_days", 0)?;
        let free = quote(tx, customer, &[(boxes, 1)])?;
        assert_eq!(tx.date(order::MODEL, free, "valid_until")?, None);
        Ok(())
    })?;
    shop.end()
}

#[test]
fn orders_with_the_same_terms_share_an_invoice() -> Res<()> {
    let mut shop = Shop::new()?;
    let (first, second, third) = shop.system(|tx| {
        let help = service(tx, "상담", "333")?;
        let customer = partner(tx, "모의상사")?;
        let term = tx.find("account.payment.term", Domain::All)?;
        let first = sell(tx, customer, &[(help, 1)])?;
        let second = sell(tx, customer, &[(help, 2)])?;
        let third = quote(tx, customer, &[(help, 3)])?;
        tx.set(order::MODEL, third, "term_id", term)?;
        order::confirm(tx, third)?;
        Ok((first, second, third))
    })?;
    let ann = shop.people.ann;
    shop.as_user(ann, |tx| {
        let ids = [first, second, third];
        tx.run_action(order::MODEL, "invoice", &ids, &vals! {})?;
        Ok(())
    })?;
    shop.system(|tx| {
        let shared = invoices(tx, first)?;
        assert_eq!(shared, invoices(tx, second)?);
        assert_ne!(shared, invoices(tx, third)?);
        assert_eq!(tx.dec(entry::MODEL, shared[0], "total")?, dec("1099"));
        // Each order keeps its own total, whatever the taxes of all of them together come to.
        assert_eq!(standing(tx, first)?, four("none", "done", "366", "0"));
        assert_eq!(standing(tx, second)?, four("none", "done", "733", "0"));
        let lonely = tx.attempt(|tx| order::cancel(tx, first));
        assert_refused(lonely, "함께 청구하고 있습니다");
        tx.run_action(entry::MODEL, "cancel", &shared, &vals! {})?;
        order::cancel(tx, first)
    })?;
    shop.end()
}

#[test]
fn a_copy_is_a_new_quotation() -> Res<()> {
    let Running { mut shop, id, .. } = running()?;
    let ann = shop.people.ann;
    shop.system(|tx| ship(tx, id, &[10]))?;
    shop.as_user(ann, |tx| {
        let copy = tx.copy(order::MODEL, id, vals! {})?;
        assert_eq!(tx.text(order::MODEL, copy, "state")?, "draft");
        assert_ne!(
            tx.text(order::MODEL, copy, "name")?,
            tx.text(order::MODEL, id, "name")?
        );
        assert_eq!(tx.date(order::MODEL, copy, "confirmed_on")?, None);
        let own = line_of(tx, copy, 0)?;
        assert_eq!(tx.dec(line::MODEL, own, "quantity")?, Dec::from(10));
        assert_eq!(tx.dec(line::MODEL, own, "delivered")?, Dec::ZERO);
        Ok(())
    })?;
    shop.end()
}

/// What was sent and billed for an order counts once, also if somebody uses the documents as a pattern for new ones.
#[test]
fn copies_of_deliveries_and_invoices_have_no_order() -> Res<()> {
    let Running { mut shop, id, .. } = running()?;
    shop.system(|tx| {
        ship(tx, id, &[10])?;
        let invoice = bill(tx, id)?;
        let known = standing(tx, id)?;
        let delivery = tx.links(order::MODEL, id, "transfer_ids")?[0];
        let copy = tx.copy("stock.transfer", delivery, vals! {})?;
        assert_eq!(tx.link("stock.transfer", copy, "sale_id")?, None);
        app_stock::steps::confirm(tx, copy)?;
        let copy = tx.copy(entry::MODEL, invoice, vals! {})?;
        assert_eq!(tx.link(entry::MODEL, copy, "sale_order_id")?, None);
        entry::post(tx, &[copy])?;
        assert_eq!(standing(tx, id)?, known);
        Ok(())
    })?;
    shop.end()
}
