//! No quotation is so large that the pages of others can't add it up any more.

use crate::hands::{add_line, click, fill, fill_cell, record};
use crate::setup::*;
use app_sale::order;
use mbase::{Json, Res};
use mkernel::*;

const HUGE: &str = "800000000000000";
const MOST: &str = "999999999999";

/// One line of a service without taxes.
fn offer(tx: &mut Tx, customer: i64, work: i64, quantity: &str, price: &str) -> Res<i64> {
    let line = vals! {
        "product_id" => work,
        "quantity" => dec(quantity),
        "unit_price" => dec(price),
        "tax_ids" => vec![Cmd::Set(Vec::new())],
    };
    let vals = vals! {
        "partner_id" => customer,
        "user_id" => seller(tx)?,
        "line_ids" => vec![Cmd::Create(line)],
    };
    tx.create(order::MODEL, vals)
}

#[test]
fn a_customer_with_huge_quotations_can_still_be_opened() -> Res<()> {
    let office = Office::new()?;
    let (ann, boss) = (office.people.ann, office.people.boss);
    let (customer, work) =
        office.system(|tx| Ok((partner(tx, "해솔상사")?, service(tx, "설치", "10")?)))?;
    let words = office.as_user(ann, |tx| {
        let mut words = Vec::new();
        for _ in 0..3 {
            words.push(refusal(tx.attempt(|tx| {
                let id = offer(tx, customer, work, "1", HUGE)?;
                order::confirm(tx, id)
            })));
        }
        Ok(words)
    })?;
    let mut browser = office.browser(boss)?;
    browser.visit(&format!("form/res.partner/{customer}"))?;
    browser.visit("report/sale.sales")?;
    for word in words {
        assert!(word.contains("너무 큽니다"), "{word}");
    }
    Ok(())
}

#[test]
fn a_quotation_stays_below_a_trillion() -> Res<()> {
    let mut shop = Shop::new()?;
    let (customer, work, id) = shop.system(|tx| {
        let customer = partner(tx, "해솔상사")?;
        let work = service(tx, "설치", "10")?;
        offer(tx, customer, work, "1", MOST)?;
        let id = offer(tx, customer, work, "2", "400000000000")?;
        Ok((customer, work, id))
    })?;
    shop.system(|tx| {
        for (quantity, price) in [
            ("1", "1000000000000"),
            ("1000000000000", "0"),
            ("1", "-1000000000000"),
            ("1000000", "1000000"),
        ] {
            let new = refusal(tx.attempt(|tx| offer(tx, customer, work, quantity, price)));
            assert!(new.contains("너무 큽니다"), "{quantity} at {price}: {new}");
        }
        // Too much to be multiplied at all.
        let error = tx
            .attempt(|tx| offer(tx, customer, work, HUGE, HUGE))
            .unwrap_err();
        assert!(error.user_message().contains("너무 큽니다"), "{error}");
        // Two lines that are fine by themselves.
        let line = line_of(tx, id, 0)?;
        let words = refusal(tx.attempt(|tx| {
            tx.copy(app_sale::line::MODEL, line, vals! {})?;
            Ok(())
        }));
        assert!(
            words.contains("문서 하나") && words.contains("너무 큽니다"),
            "{words}"
        );
        // In dollars it is little, but in won it isn't.
        let dollar = tx.xid("base.currency/USD")?;
        tx.set("res.currency", dollar, "active", true)?;
        let vals = vals! { "currency_id" => dollar, "value" => dec("1400") };
        tx.create("res.currency.rate", vals)?;
        let vals = vals! { "name" => "수출", "currency_id" => dollar };
        let abroad = tx.create("product.pricelist", vals)?;
        let words = refusal(tx.attempt(|tx| {
            tx.set(order::MODEL, id, "pricelist_id", abroad)?;
            let line = line_of(tx, id, 0)?;
            let vals = vals! { "quantity" => 1, "unit_price" => dec("1000000000") };
            tx.write(app_sale::line::MODEL, &[line], vals)
        }));
        assert!(words.contains("회사 통화"), "{words}");
        Ok(())
    })?;
    shop.end()
}

/// A loss is a figure of the reports as well.
#[test]
fn a_huge_loss_is_no_quotation() -> Res<()> {
    let mut shop = Shop::new()?;
    shop.system(|tx| {
        let customer = partner(tx, "해솔상사")?;
        let gold = service(tx, "금괴 보관", "10")?;
        tx.set("product.product", gold, "cost", dec("900000000000"))?;
        let words = refusal(tx.attempt(|tx| offer(tx, customer, gold, "900", "1")));
        assert!(words.contains("너무 큽니다"), "{words}");
        Ok(())
    })?;
    shop.end()
}

/// The reason stands at the input, and what was typed stays.
#[test]
fn a_seller_sees_which_figure_is_too_large() -> Res<()> {
    let office = Office::new()?;
    let (customer, _) =
        office.system(|tx| Ok((partner(tx, "해솔상사")?, service(tx, "설치", "10")?)))?;
    let work = office.system(|tx| {
        Ok(tx
            .find("product.product", field("name").eq("설치"))?
            .unwrap())
    })?;
    let mut browser = office.browser(office.people.ann)?;
    browser.visit(&format!("form/{}/new", order::MODEL))?;
    fill(&mut browser, "partner_id", record(customer))?;
    add_line(&mut browser)?;
    fill_cell(&mut browser, 0, "product_id", record(work))?;
    fill_cell(&mut browser, 0, "unit_price", Json::from(HUGE))?;
    click(&mut browser, "save")?;
    let all = format!("{} {}", browser.data("main", ""), browser.notice());
    assert!(all.contains("너무 큽니다"), "{all}");
    assert_eq!(office.system(|tx| tx.count(order::MODEL, Domain::All))?, 0);
    Ok(())
}
