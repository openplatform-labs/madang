use crate::setup::*;
use app_base::{partner, product};
use app_commerce::{channel, mark};
use app_sale::order;
use mbase::Res;
use mkernel::*;

fn names(shop: &mut Shop, side: &Side, body: &str) -> Res<Vec<String>> {
    let told = shop.ask(side, "products", body)?;
    let rows = told.arr("rows")?;
    rows.iter()
        .map(|it| Ok(it.str("name")?.to_string()))
        .collect()
}

#[test]
fn each_sees_what_is_shown_to_them() -> Res<()> {
    for mut shop in Shop::each()? {
        let (gap, eul, place, customer) = (
            shop.gap.clone(),
            shop.eul.clone(),
            shop.channel,
            shop.gap.customer,
        );
        shop.work(|tx| {
            let top = tx.create(product::CATEGORY, vals! { "name" => "공구" })?;
            let low = tx.create(
                product::CATEGORY,
                vals! { "name" => "렌치", "parent_id" => top },
            )?;
            let vals = vals! {
                "name" => "갑만", "category_ids" => vec![top],
                "partner_ids" => vec![customer],
            };
            let only = tx.create(channel::CATALOG, vals)?;
            put(tx, place, only)?;
            let wrench = goods(tx, "렌치 12", 50, None)?;
            let unsold = goods(tx, "안 파는 렌치", 50, None)?;
            for (id, sells) in [(wrench, true), (unsold, false)] {
                let template = tx.link(product::MODEL, id, "template_id")?.unwrap();
                let vals = vals! { "category_id" => low, "can_sell" => sells };
                tx.write(product::TEMPLATE, &[template], vals)?;
            }
            goods(tx, "아무 데도 없음", 50, None)?;
            Ok(())
        })?;
        assert_eq!(names(&mut shop, &gap, "{}")?, ["렌치 12", "볼트"]);
        assert_eq!(names(&mut shop, &gap, r#"{"text":"렌"}"#)?, ["렌치 12"]);
        assert_eq!(names(&mut shop, &eul, "{}")?, ["볼트"]);
        assert!(names(&mut shop, &eul, r#"{"text":"렌치"}"#)?.is_empty());
        // An archived catalog shows nothing.
        let catalog = shop.catalog;
        shop.work(|tx| tx.set(channel::CATALOG, catalog, "active", false))?;
        assert!(names(&mut shop, &eul, "{}")?.is_empty());
        shop.end()?;
    }
    Ok(())
}

#[test]
fn a_page_has_fifty() -> Res<()> {
    for mut shop in Shop::each()? {
        let (gap, catalog) = (shop.gap.clone(), shop.catalog);
        shop.work(|tx| {
            for no in 0..60 {
                goods(tx, &format!("너트 {no:02}"), 10, Some(catalog))?;
            }
            Ok(())
        })?;
        let first = shop.ask(&gap, "products", "{}")?;
        assert_eq!((first.arr("rows")?.len(), first.bool("more")?), (50, true));
        let rest = shop.ask(&gap, "products", r#"{"skip":50}"#)?;
        assert_eq!((rest.arr("rows")?.len(), rest.bool("more")?), (11, false));
        let mut marks: Vec<String> = Vec::new();
        for row in first.arr("rows")?.iter().chain(rest.arr("rows")?) {
            marks.push(row.str("mark")?.to_string());
        }
        let ask = |marks: &[String]| {
            let line = |mark: &String| format!(r#"{{"mark":"{mark}","quantity":1}}"#);
            let lines: Vec<String> = marks.iter().map(line).collect();
            format!(r#"{{"lines":[{}]}}"#, lines.join(","))
        };
        assert_eq!(
            shop.ask(&gap, "prices", &ask(&marks[..50]))?
                .arr("rows")?
                .len(),
            50
        );
        assert!(shop.ask(&gap, "prices", &ask(&marks[..51])).is_err());
        let twice = [marks[0].clone(), marks[0].clone()];
        assert!(shop.ask(&gap, "prices", &ask(&twice)).is_err());
        for skip in ["-1", "\"1\"", "1.5"] {
            assert!(
                shop.ask(&gap, "products", &format!(r#"{{"skip":{skip}}}"#))
                    .is_err()
            );
        }
        shop.end()?;
    }
    Ok(())
}

#[test]
fn the_stock_is_a_word() -> Res<()> {
    for mut shop in Shop::each()? {
        let (gap, mark, bolt, place) =
            (shop.gap.clone(), shop.mark.clone(), shop.bolt, shop.channel);
        shop.work(|tx| give(tx, bolt, "437"))?;
        let ask = |quantity| format!(r#"{{"lines":[{{"mark":"{mark}","quantity":{quantity}}}]}}"#);
        for (quantity, word) in [(437, "있음"), (438, "문의")] {
            let told = shop.ask(&gap, "prices", &ask(quantity))?;
            assert_eq!(told.path("/rows/0/stock").unwrap().as_str(), Some(word));
            // The mark is random and may have these digits by chance.
            let rest = told.to_string().replace(&mark, "");
            assert!(!rest.contains("437"), "{told}");
        }
        shop.work(|tx| tx.set(channel::MODEL, place, "tells_stock", false))?;
        assert!(
            shop.ask(&gap, "prices", &ask(1))?
                .path("/rows/0/stock")
                .is_none()
        );
        shop.end()?;
    }
    Ok(())
}

/// Goods and orders from before, that no customer has asked for yet.
#[test]
fn what_was_there_before_gets_its_mark_when_it_is_told() -> Res<()> {
    for mut shop in Shop::each()? {
        let (gap, catalog, person) = (shop.gap.clone(), shop.catalog, shop.gap.person);
        let seller = shop.seller;
        shop.work(|tx| {
            let old = goods(tx, "오래된 것", 10, Some(catalog))?;
            let lines = vec![Cmd::Create(vals! { "product_id" => old, "quantity" => 2 })];
            let vals = vals! { "partner_id" => person, "user_id" => seller, "line_ids" => lines };
            let made = tx.create(order::MODEL, vals.clone())?;
            order::confirm(tx, made)?;
            // A quotation that we are still writing.
            tx.create(order::MODEL, vals.clone())?;
            // One that they have and haven't ordered from.
            let sent = tx.create(order::MODEL, vals)?;
            order::send(tx, sent)?;
            assert_eq!(tx.count(mark::MODEL, field("model").eq(order::MODEL))?, 0);
            Ok(())
        })?;
        let told = shop.ask(&gap, "orders", "{}")?;
        assert_eq!(told.arr("rows")?.len(), 1);
        let name = told
            .path("/rows/0/mark")
            .unwrap()
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(name.len(), 32);
        let one = shop.ask(&gap, "orders/one", &format!(r#"{{"mark":"{name}"}}"#))?;
        assert!(one.to_string().contains("오래된 것"));
        // The same one every time.
        assert_eq!(
            shop.ask(&gap, "orders", "{}")?.to_string(),
            told.to_string()
        );
        assert!(names(&mut shop, &gap, "{}")?.contains(&"오래된 것".to_string()));
        shop.work(|tx| {
            assert_eq!(tx.count(mark::MODEL, field("model").eq(order::MODEL))?, 1);
            assert_eq!(tx.count(mark::MODEL, field("model").eq(partner::MODEL))?, 0);
            Ok(())
        })?;
        shop.end()?;
    }
    Ok(())
}
