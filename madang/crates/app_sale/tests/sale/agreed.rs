//! With whom and about what an order can be agreed, and that its days stay as they were agreed.

use crate::hands::{click, fill, words};
use crate::setup::*;
use app_account::entry;
use app_sale::{line, order};
use mbase::{Json, Res};
use mkernel::*;

const PARTNER: &str = "res.partner";
const PRODUCT: &str = "product.product";

#[test]
fn nothing_archived_is_sold_anew() -> Res<()> {
    let mut shop = Shop::new()?;
    let ann = shop.people.ann;
    let [quote_id, kim, firm, boxes] = shop.system(|tx| {
        let vals = vals! { "name" => "모의상사", "type" => "company" };
        let firm = tx.create(PARTNER, vals)?;
        let vals = vals! { "name" => "김하나", "type" => "contact", "parent_id" => firm };
        let kim = tx.create(PARTNER, vals)?;
        let boxes = goods(tx, "포장 상자", "1000", 20)?;
        let tape = goods(tx, "테이프", "500", 20)?;
        Ok([quote(tx, kim, &[(tape, 1), (boxes, 2)])?, kim, firm, boxes])
    })?;
    for (model, id, name) in [
        (PARTNER, kim, "김하나"),
        (PARTNER, firm, "모의상사"),
        (PRODUCT, boxes, "포장 상자"),
    ] {
        shop.system(|tx| tx.set(model, id, "active", false))?;
        // It is not worth asking anything about it.
        let words = shop.as_user(ann, |tx| {
            Ok(refusal(tx.attempt(|tx| press(tx, quote_id, "confirm"))))
        })?;
        assert!(words.contains("보관한") && words.contains(name), "{words}");
        shop.system(|tx| {
            assert_eq!(tx.text(order::MODEL, quote_id, "state")?, "draft");
            // A company takes its contacts along.
            tx.write(PARTNER, &[kim, firm], vals! { "active" => true })?;
            tx.set(model, id, "active", true)
        })?;
    }
    shop.as_user(ann, |tx| press(tx, quote_id, "confirm"))?;
    shop.end()
}

/// An order that runs takes new lines too. The input offers nothing archived, but it may have been open before.
#[test]
fn nothing_archived_joins_a_running_order() -> Res<()> {
    let mut shop = Shop::new()?;
    let (id, tape) = shop.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let boxes = goods(tx, "포장 상자", "1000", 20)?;
        let tape = goods(tx, "테이프", "500", 20)?;
        let id = sell(tx, customer, &[(boxes, 10)])?;
        tx.set(PRODUCT, boxes, "active", false)?;
        tx.set(PRODUCT, tape, "active", false)?;
        Ok((id, tape))
    })?;
    let ann = shop.people.ann;
    shop.as_user(ann, |tx| {
        let own = line_of(tx, id, 0)?;
        let new = vals! { "order_id" => id, "product_id" => tape, "quantity" => 1 };
        for result in [
            tx.attempt(|tx| tx.create(line::MODEL, new).map(|_| ())),
            tx.attempt(|tx| tx.set(line::MODEL, own, "product_id", tape)),
        ] {
            let words = refusal(result);
            assert!(
                words.contains("보관한 상품") && words.contains("테이프"),
                "{words}"
            );
        }
        // More of what was agreed is fine.
        tx.set(line::MODEL, own, "quantity", 12)
    })?;
    shop.end()
}

/// What was agreed before is sent, invoiced, paid, brought back and refunded.
#[test]
fn an_order_is_finished_also_if_everything_of_it_is_archived() -> Res<()> {
    let mut shop = Shop::new()?;
    let (id, customer, boxes) = shop.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let boxes = goods(tx, "포장 상자", "1000", 20)?;
        Ok((sell(tx, customer, &[(boxes, 10)])?, customer, boxes))
    })?;
    shop.system(|tx| {
        tx.set(PARTNER, customer, "active", false)?;
        tx.set(PRODUCT, boxes, "active", false)
    })?;
    shop.system(|tx| {
        ship(tx, id, &[6])?;
        ship(tx, id, &[4])?;
        let bill = bill(tx, id)?;
        tx.run_action(entry::MODEL, "pay", &[bill], &vals! {})?;
        let line = line_of(tx, id, 0)?;
        bring_back(tx, line, 4)
    })?;
    shop.system(|tx| {
        let refund = bill(tx, id)?;
        assert_eq!(tx.text(entry::MODEL, refund, "kind")?, "sale_refund");
        assert_eq!(tx.text(order::MODEL, id, "invoice_state")?, "done");
        Ok(())
    })?;
    shop.end()
}

#[test]
fn the_days_of_an_order_stay() -> Res<()> {
    let mut shop = Shop::new()?;
    let ann = shop.people.ann;
    let (id, today) = shop.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let boxes = goods(tx, "포장 상자", "1000", 20)?;
        let id = quote(tx, customer, &[(boxes, 2)])?;
        tx.set(order::MODEL, id, "date", day("2026-12-20"))?;
        Ok((id, tx.today()))
    })?;
    shop.as_user(ann, |tx| {
        tx.set(order::MODEL, id, "date", day("2026-12-21"))?;
        press(tx, id, "confirm")
    })?;
    let before = Some(day("2026-12-01"));
    for state in ["confirmed", "cancelled"] {
        shop.system(|tx| {
            assert_eq!(tx.text(order::MODEL, id, "state")?, state);
            for (name, label) in [("date", "'견적일'"), ("confirmed_on", "'주문일'")] {
                let result = tx.attempt(|tx| tx.set(order::MODEL, id, name, before));
                let words = refusal(result);
                assert!(words.contains(label), "{state}: {words}");
            }
            Ok(())
        })?;
        if state == "confirmed" {
            shop.as_user(ann, |tx| press(tx, id, "cancel"))?;
        }
    }
    shop.as_user(ann, |tx| {
        press(tx, id, "reset")?;
        assert_eq!(tx.date(order::MODEL, id, "date")?, Some(today));
        assert_eq!(tx.date(order::MODEL, id, "confirmed_on")?, None);
        Ok(())
    })?;
    shop.as_user(ann, |tx| tx.set(order::MODEL, id, "date", before))?;
    shop.end()
}

/// The form doesn't offer it, and what a browser sends all the same is not taken.
#[test]
fn a_browser_changes_no_day_of_an_order() -> Res<()> {
    let office = Office::new()?;
    let ann = office.people.ann;
    let id = office.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let boxes = goods(tx, "포장 상자", "1000", 20)?;
        quote(tx, customer, &[(boxes, 2)])
    })?;
    let place = format!("form/{}/{id}", order::MODEL);
    let days = |tx: &mut Tx| {
        Ok((
            tx.date(order::MODEL, id, "date")?,
            tx.date(order::MODEL, id, "confirmed_on")?,
        ))
    };
    // Opened before the order was confirmed, and saved after it.
    let mut late = office.browser(ann)?;
    late.visit(&place)?;
    click(&mut late, "edit")?;
    fill(&mut late, "date", Json::from("2026-12-01"))?;
    office.system(|tx| order::confirm(tx, id))?;
    let agreed = office.system(days)?;
    click(&mut late, "save")?;
    let notice = words(&late, "main", "/notice") + &late.notice();
    assert!(notice.contains("다른 사람이"), "{notice}");
    assert_eq!(office.system(days)?, agreed);
    // Opened as an order.
    for (name, reason) in [
        ("date", "되돌렸습니다: 견적일"),
        ("confirmed_on", "고칠 수 없는 항목"),
    ] {
        let mut browser = office.browser(ann)?;
        browser.visit(&place)?;
        click(&mut browser, "edit")?;
        browser.put("main", &format!("/draft/{name}"), Json::from("2026-12-01"));
        click(&mut browser, "save")?;
        let notice = words(&browser, "main", "/notice");
        assert!(notice.contains(reason), "{notice}");
        assert_eq!(office.system(days)?, agreed);
    }
    Ok(())
}
