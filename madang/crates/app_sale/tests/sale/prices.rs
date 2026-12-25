//! Prices follow the list until somebody types another one or the customer has agreed.

use crate::setup::*;
use app_sale::{line, order};
use mbase::{Dec, Res};
use mkernel::*;

struct Counter {
    shop: Shop,
    customer: i64,
    boxes: i64,
}

/// A customer with a list on which ten or more are cheaper.
fn counter() -> Res<Counter> {
    let mut shop = Shop::new()?;
    let (customer, boxes) = shop.system(|tx| {
        let boxes = goods(tx, "포장 상자", "1000", 100)?;
        let rule = vals! { "min_quantity" => 10, "method" => "discount", "percent" => 20 };
        let list = vals! { "name" => "도매", "rule_ids" => vec![Cmd::Create(rule)] };
        let list = tx.create("product.pricelist", list)?;
        let customer = vals! { "name" => "모의상사", "pricelist_id" => list };
        Ok((tx.create("res.partner", customer)?, boxes))
    })?;
    Ok(Counter {
        shop,
        customer,
        boxes,
    })
}

/// The price for one and the discount.
fn price(tx: &mut Tx, id: i64) -> Res<(Dec, Dec)> {
    let own = line_of(tx, id, 0)?;
    Ok((
        tx.dec(line::MODEL, own, "unit_price")?,
        tx.dec(line::MODEL, own, "discount")?,
    ))
}

#[test]
fn the_price_follows_the_quantity_until_somebody_types_one() -> Res<()> {
    let Counter {
        mut shop,
        customer,
        boxes,
    } = counter()?;
    let ann = shop.people.ann;
    shop.as_user(ann, |tx| {
        let id = quote(tx, customer, &[(boxes, 1)])?;
        let own = line_of(tx, id, 0)?;
        assert_eq!(price(tx, id)?, (dec("1000"), Dec::ZERO));
        tx.set(line::MODEL, own, "quantity", 10)?;
        assert_eq!(price(tx, id)?, (dec("1000"), dec("20")));
        tx.set(line::MODEL, own, "unit_price", 900)?;
        tx.set(line::MODEL, own, "discount", 0)?;
        tx.set(line::MODEL, own, "quantity", 1)?;
        assert_eq!(price(tx, id)?, (dec("900"), Dec::ZERO));
        press(tx, id, "reprice")?;
        assert_eq!(price(tx, id)?, (dec("1000"), Dec::ZERO));
        tx.set(line::MODEL, own, "quantity", 12)?;
        assert_eq!(price(tx, id)?, (dec("1000"), dec("20")));
        Ok(())
    })?;
    shop.end()
}

#[test]
fn a_price_that_comes_with_a_new_line_stays() -> Res<()> {
    let Counter {
        mut shop,
        customer,
        boxes,
    } = counter()?;
    shop.system(|tx| {
        let row = vals! { "product_id" => boxes, "quantity" => 2, "unit_price" => 750 };
        let vals = vals! { "partner_id" => customer, "user_id" => seller(tx)?, "line_ids" => vec![Cmd::Create(row)] };
        let id = tx.create(order::MODEL, vals)?;
        assert_eq!(price(tx, id)?, (dec("750"), Dec::ZERO));
        let own = line_of(tx, id, 0)?;
        tx.set(line::MODEL, own, "quantity", 30)?;
        assert_eq!(price(tx, id)?, (dec("750"), Dec::ZERO));
        // Another unit needs another price.
        tx.set(line::MODEL, own, "unit_id", tx.xid("base.unit/dozen")?)?;
        assert_eq!(price(tx, id)?, (dec("12000"), dec("20")));
        Ok(())
    })?;
    shop.end()
}

#[test]
fn an_agreed_price_stays() -> Res<()> {
    let Counter {
        mut shop,
        customer,
        boxes,
    } = counter()?;
    let id = shop.system(|tx| sell(tx, customer, &[(boxes, 1)]))?;
    shop.system(|tx| {
        tx.set("product.product", boxes, "list_price", 5000)?;
        let own = line_of(tx, id, 0)?;
        tx.set(line::MODEL, own, "quantity", 20)?;
        assert_eq!(price(tx, id)?, (dec("1000"), Dec::ZERO));
        // It can still be changed by hand, as long as no invoice counts on it.
        tx.set(line::MODEL, own, "unit_price", 980)?;
        ship(tx, id, &[20])?;
        bill(tx, id)?;
        let late = tx.attempt(|tx| tx.set(line::MODEL, own, "unit_price", 990));
        assert!(refusal(late).contains("이미 송장에 있어"));
        let other = tx.attempt(|tx| tx.set(order::MODEL, id, "pricelist_id", Value::Null));
        assert!(refusal(other).contains("바꿀 수 없습니다"));
        Ok(())
    })?;
    shop.end()
}

#[test]
fn a_line_does_not_repeat_the_name_of_its_product() -> Res<()> {
    let mut shop = Shop::new()?;
    shop.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let plain = goods(tx, "포장 상자", "1000", 0)?;
        let vals =
            vals! { "name" => "맞춤 상자", "list_price" => 2000, "sale_text" => "3주 걸립니다." };
        let known = tx.create("product.product", vals)?;
        let id = quote(tx, customer, &[(plain, 1), (known, 1)])?;
        let mut texts = Vec::new();
        for own in tx.links(order::MODEL, id, "line_ids")? {
            texts.push(tx.text(line::MODEL, own, "name")?);
        }
        assert_eq!(texts, vec!["", "3주 걸립니다."]);
        Ok(())
    })?;
    shop.end()
}

#[test]
fn profit_is_what_the_goods_do_not_cost() -> Res<()> {
    let mut shop = Shop::new()?;
    shop.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let boxes = goods(tx, "포장 상자", "1000", 0)?;
        let id = quote(tx, customer, &[(boxes, 10)])?;
        assert_eq!(tx.dec(order::MODEL, id, "margin")?, dec("4000"));
        assert_eq!(tx.dec(order::MODEL, id, "margin_percent")?, dec("40"));
        let own = line_of(tx, id, 0)?;
        tx.set(line::MODEL, own, "discount", 50)?;
        assert_eq!(tx.dec(order::MODEL, id, "margin")?, dec("-1000"));
        Ok(())
    })?;
    shop.end()
}
