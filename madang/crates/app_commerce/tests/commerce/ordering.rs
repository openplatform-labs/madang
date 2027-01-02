use crate::setup::*;
use app_base::{partner, product};
use app_commerce::{channel, member, order as ours};
use app_sale::order;
use mbase::Res;
use mkernel::*;

fn orders(shop: &mut Shop) -> Res<Vec<i64>> {
    shop.work(|tx| tx.search(order::MODEL, Domain::All))
}

#[test]
fn the_sums_are_those_of_the_design() -> Res<()> {
    for mut shop in Shop::each()? {
        let mark = shop.mark.clone();
        for (side, many, one, whole) in [
            (shop.gap.clone(), "800", "850", "105600"),
            (shop.eul.clone(), "900", "900", "118800"),
        ] {
            for (quantity, price) in [(120, many), (1, one)] {
                let body = format!(r#"{{"lines":[{{"mark":"{mark}","quantity":{quantity}}}]}}"#);
                let told = shop.ask(&side, "prices", &body)?;
                assert_eq!(told.arr("rows")?[0].dec("price")?, dec(price));
            }
            let (_, total) = shop.cart(&side, &mark, 120)?;
            assert_eq!(dec(&total), dec(whole));
        }
        // What was only asked has left nothing.
        assert!(orders(&mut shop)?.is_empty());
        let first = shop.order(&shop.gap.clone(), &mark, 1)?;
        assert!(
            first
                .path("/order/name")
                .unwrap()
                .as_str()
                .unwrap()
                .ends_with("0001")
        );
        shop.end()?;
    }
    Ok(())
}

#[test]
fn one_cart_makes_one_order() -> Res<()> {
    for mut shop in Shop::each()? {
        let (gap, mark, seller) = (shop.gap.clone(), shop.mark.clone(), shop.seller);
        let (cart, total) = shop.cart(&gap, &mark, 120)?;
        assert!(said(&shop.ask(&gap, "orders/new", &placing(&cart, 2, &total))).starts_with("409"));
        let first = shop
            .ask(&gap, "orders/new", &placing(&cart, 1, &total))?
            .to_string();
        for _ in 0..100 {
            let again = shop.ask(&gap, "orders/new", &placing(&cart, 1, &total))?;
            assert_eq!(again.to_string(), first);
        }
        // It stays closed.
        let body = format!(r#"{{"cart":"{cart}","lines":[{{"mark":"{mark}","quantity":1}}]}}"#);
        assert!(said(&shop.ask(&gap, "cart", &body)).starts_with("409"));
        let person = gap.person;
        let member = gap.member;
        shop.db.run(&Ctx::user(seller), |tx| {
            let all = tx.search(order::MODEL, Domain::All)?;
            assert_eq!(all.len(), 1);
            let id = all[0];
            assert_eq!(tx.text(order::MODEL, id, "state")?, "sent");
            assert_eq!(tx.link(order::MODEL, id, "user_id")?, Some(seller));
            assert_eq!(tx.link(order::MODEL, id, "partner_id")?, Some(person));
            assert_eq!(tx.link(order::MODEL, id, ours::MEMBER)?, Some(member));
            assert_eq!(tx.dec(order::MODEL, id, ours::SUM)?, dec("105600"));
            // The history says who it was.
            let history = tx.history(order::MODEL, id)?;
            assert!(history.iter().any(|it| it.user.contains("갑회사 구매자")));
            order::confirm(tx, id)
        })?;
        let told = shop.ask(&gap, "orders", "{}")?.to_string();
        assert!(told.contains("확정"), "{told}");
        shop.end()?;
    }
    Ok(())
}

#[test]
fn another_price_makes_no_order() -> Res<()> {
    for mut shop in Shop::each()? {
        let (gap, mark, bolt) = (shop.gap.clone(), shop.mark.clone(), shop.bolt);
        let (cart, total) = shop.cart(&gap, &mark, 120)?;
        shop.work(|tx| {
            let rule = field("product_id").eq(bolt).and(field("price").eq(800));
            let rule = tx.find("product.pricelist.item", rule)?.unwrap();
            tx.set("product.pricelist.item", rule, "price", 820)
        })?;
        let told = shop.ask(&gap, "orders/new", &placing(&cart, 1, &total))?;
        assert_eq!(dec(told.str("changed")?), dec("108240"));
        assert!(orders(&mut shop)?.is_empty());
        // Goods that were taken from the shop in between.
        shop.work(|tx| {
            let template = tx.link(product::MODEL, bolt, "template_id")?.unwrap();
            tx.set(
                product::TEMPLATE,
                template,
                channel::CATALOGS,
                Vec::<i64>::new(),
            )
        })?;
        let late = said(&shop.ask(&gap, "orders/new", &placing(&cart, 1, "108240")));
        assert!(late.starts_with("409"), "{late}");
        assert!(orders(&mut shop)?.is_empty());
        shop.end()?;
    }
    Ok(())
}

#[test]
fn a_shop_may_confirm_by_itself_but_not_without_a_price() -> Res<()> {
    for mut shop in Shop::each()? {
        let (gap, place, catalog, mark) = (
            shop.gap.clone(),
            shop.channel,
            shop.catalog,
            shop.mark.clone(),
        );
        let gift = shop.work(|tx| {
            tx.set(channel::MODEL, place, "confirms_itself", true)?;
            let gift = goods(tx, "아직 가격 없음", 0, Some(catalog))?;
            app_commerce::mark::of(tx, product::MODEL, gift)
        })?;
        let told = shop.order(&gap, &mark, 2)?;
        assert_eq!(told.path("/order/state").unwrap().as_str(), Some("확정"));
        let body = format!(r#"{{"lines":[{{"mark":"{gift}","quantity":1}}]}}"#);
        let price = shop.ask(&gap, "prices", &body)?;
        assert!(price.path("/rows/0/price").unwrap().is_null());
        let both = format!(
            r#"{{"lines":[{{"mark":"{gift}","quantity":1}},{{"mark":"{mark}","quantity":1}}]}}"#
        );
        let cart = shop.ask(&gap, "cart", &both)?.str("cart")?.to_string();
        let total = shop.ask(&gap, "cart/total", &format!(r#"{{"cart":"{cart}"}}"#))?;
        let total = total.str("total")?.to_string();
        let told = shop.ask(&gap, "orders/new", &placing(&cart, 1, &total))?;
        assert_eq!(told.path("/order/state").unwrap().as_str(), Some("접수"));
        shop.end()?;
    }
    Ok(())
}

#[test]
fn what_goes_with_the_goods() -> Res<()> {
    for mut shop in Shop::each()? {
        let (gap, eul, mark) = (shop.gap.clone(), shop.eul.clone(), shop.mark.clone());
        let customer = gap.customer;
        let depot = shop.work(|tx| {
            let vals = vals! { "name" => "갑 창고", "type" => "delivery", "parent_id" => customer };
            let depot = tx.create(partner::MODEL, vals)?;
            tx.set(partner::MODEL, depot, "street", "창고길 7")?;
            Ok(depot)
        })?;
        let told = shop.ask(&gap, "addresses", "{}")?;
        let rows = told.arr("rows")?;
        let row = rows
            .iter()
            .find(|it| it.to_string().contains("창고길 7"))
            .unwrap();
        let place = row.str("mark")?.to_string();
        let (cart, total) = shop.cart(&gap, &mark, 1)?;
        let body = |cart: &str, total: &str, place: &str, reference: &str| {
            format!(
                r#"{{"cart":"{cart}","version":1,"total":"{total}","address":"{place}","reference":"{reference}"}}"#
            )
        };
        let long = "x".repeat(101);
        assert!(
            shop.ask(&gap, "orders/new", &body(&cart, &total, &place, &long))
                .is_err()
        );
        shop.ask(&gap, "orders/new", &body(&cart, &total, &place, "PO-77"))?;
        let all = orders(&mut shop)?;
        shop.work(|tx| {
            assert_eq!(
                tx.link(order::MODEL, all[0], "delivery_partner_id")?,
                Some(depot)
            );
            assert_eq!(tx.text(order::MODEL, all[0], "customer_ref")?, "PO-77");
            Ok(())
        })?;
        // Nobody sends goods to another.
        let (cart, total) = shop.cart(&eul, &mark, 1)?;
        let other = said(&shop.ask(&eul, "orders/new", &body(&cart, &total, &place, "")));
        assert!(other.starts_with("404"), "{other}");
        shop.end()?;
    }
    Ok(())
}

#[test]
fn a_role_says_what_somebody_may_do() -> Res<()> {
    for mut shop in Shop::each()? {
        let (gap, mark) = (shop.gap.clone(), shop.mark.clone());
        shop.order(&gap, &mark, 1)?;
        let (cart, total) = shop.cart(&gap, &mark, 1)?;
        let member = gap.member;
        shop.work(|tx| {
            let vals = vals! { "role" => "viewer", "sees_prices" => false };
            tx.write(member::MODEL, &[member], vals)
        })?;
        let lines = format!(r#"{{"lines":[{{"mark":"{mark}","quantity":1}}]}}"#);
        for (path, body) in [
            ("cart", lines.clone()),
            ("prices", lines),
            ("cart/one", format!(r#"{{"cart":"{cart}"}}"#)),
            ("cart/total", format!(r#"{{"cart":"{cart}"}}"#)),
            ("orders/new", placing(&cart, 1, &total)),
            ("invoices", "{}".to_string()),
        ] {
            let told = said(&shop.ask(&gap, path, &body));
            assert!(told.starts_with("403"), "{path}: {told}");
        }
        let told = shop.ask(&gap, "orders", "{}")?;
        let order = told
            .path("/rows/0/mark")
            .unwrap()
            .as_str()
            .unwrap()
            .to_string();
        let one = shop.ask(&gap, "orders/one", &format!(r#"{{"mark":"{order}"}}"#))?;
        for told in [told, one] {
            for word in ["total", "price", "untaxed"] {
                assert!(
                    !told.to_string().contains(&format!("\"{word}\"")),
                    "{word}: {told}"
                );
            }
        }
        shop.end()?;
    }
    Ok(())
}

/// The one who makes the order is the customer, and that must never be who looks after it.
#[test]
fn a_customer_whom_nobody_looks_after() -> Res<()> {
    for mut shop in Shop::each()? {
        let (gap, mark, seller) = (shop.gap.clone(), shop.mark.clone(), shop.seller);
        shop.work(|tx| tx.set(partner::MODEL, gap.customer, "user_id", Value::Null))?;
        shop.order(&gap, &mark, 1)?;
        // Nor somebody who doesn't sell any more.
        shop.work(|tx| {
            tx.set(partner::MODEL, gap.customer, "user_id", seller)?;
            tx.set("res.users", seller, "active", false)
        })?;
        shop.order(&gap, &mark, 1)?;
        for id in orders(&mut shop)? {
            let who = shop.work(|tx| tx.link(order::MODEL, id, "user_id"))?;
            assert_eq!(who, None);
        }
        shop.end()?;
    }
    Ok(())
}
