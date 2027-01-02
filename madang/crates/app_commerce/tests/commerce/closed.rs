//! 을 asks for everything that 갑 has, and hears the same as of something that isn't there.

use crate::setup::*;
use app_account::entry;
use app_base::{partner, product};
use app_commerce::{channel, mark};
use app_sale::{billing, order};
use app_stock::{complete, transfer};
use mbase::Res;
use mkernel::*;

fn bodies(mark: &str, good: &str, total: &str) -> Vec<(&'static str, String)> {
    let lines = |mark: &str| format!(r#""lines":[{{"mark":"{mark}","quantity":120}}]"#);
    vec![
        ("orders/one", format!(r#"{{"mark":"{mark}"}}"#)),
        ("cart/one", format!(r#"{{"cart":"{mark}"}}"#)),
        ("cart/total", format!(r#"{{"cart":"{mark}"}}"#)),
        ("orders/new", placing(mark, 1, total)),
        ("prices", format!("{{{}}}", lines(mark))),
        ("cart", format!("{{{}}}", lines(mark))),
        ("cart", format!(r#"{{"cart":"{mark}",{}}}"#, lines(good))),
        ("products", format!(r#"{{"skip":"{mark}"}}"#)),
    ]
}

#[test]
fn nobody_hears_of_another() -> Res<()> {
    for mut shop in Shop::each()? {
        let (gap, eul, bolt, good) = (
            shop.gap.clone(),
            shop.eul.clone(),
            shop.bolt,
            shop.mark.clone(),
        );
        let (place, customer) = (shop.channel, gap.customer);
        let (own, hidden) = shop.work(|tx| {
            let vals = vals! {
                "name" => "갑만", "partner_ids" => vec![customer],
            };
            let only = tx.create(channel::CATALOG, vals)?;
            put(tx, place, only)?;
            let own = goods(tx, "갑회사전용품", 77, Some(only))?;
            let hidden = goods(tx, "숨긴상품", 88, None)?;
            Ok((
                mark::of(tx, product::MODEL, own)?,
                mark::of(tx, product::MODEL, hidden)?,
            ))
        })?;
        let (cart, total) = shop.cart(&gap, &good, 120)?;
        let (waiting, _) = shop.cart(&gap, &own, 3)?;
        shop.ask(&gap, "orders/new", &placing(&cart, 1, &total))?;
        shop.work(|tx| {
            let one = tx.find(order::MODEL, Domain::All)?.unwrap();
            tx.post(order::MODEL, one, SECRET)?;
            order::confirm(tx, one)?;
            give(tx, bolt, "500")?;
            let out = tx.find(transfer::MODEL, field("sale_id").eq(one))?.unwrap();
            let today = tx.today();
            complete::complete(tx, out, today)?;
            let due = billing::due(tx, one)?;
            let bill = billing::create(tx, &[due])?;
            entry::post(tx, &bill)
        })?;
        // 갑 has it all, and its marks are made by asking.
        let mut marks = vec![cart, waiting, own, hidden];
        let mut mine = Vec::new();
        for path in ["orders", "shipments", "invoices", "addresses", "products"] {
            let told = shop.ask(&gap, path, "{}")?;
            for row in told.arr("rows")? {
                let mark = row.str("mark")?.to_string();
                if mark != good {
                    marks.push(mark);
                }
            }
            mine.push((path, told));
        }
        for (path, told) in &mine {
            assert!(!told.arr("rows")?.is_empty(), "{path}");
            let text = told.to_string();
            for word in [SECRET, "숨긴", "가격표", "담당", "을회사"] {
                assert!(!text.contains(word), "{path}: {word} in {text}");
            }
        }
        // The numbers of the records are nobody's business either.
        let all = shop.work(|tx| tx.search(partner::MODEL, Domain::All))?;
        marks.extend(all.iter().map(|id| id.to_string()));
        let nowhere = "0".repeat(32);
        let words = [
            "갑",
            "숨긴",
            SECRET,
            "800",
            "850",
            "105600",
            "313",
            "가격표",
            "담당",
            "77",
            "88",
        ];
        let mut asked = 0;
        for it in &marks {
            let none = bodies(&nowhere, &good, &total);
            for ((path, body), (_, none)) in bodies(it, &good, &total).iter().zip(none) {
                let one = said(&shop.ask(&eul, path, body));
                assert_eq!(one, said(&shop.ask(&eul, path, &none)), "{path} {body}");
                assert!(
                    words.iter().all(|word| !one.contains(word)),
                    "{path}: {one}"
                );
                asked += 1;
            }
        }
        assert!(asked > 100, "{asked}");
        for path in ["orders", "shipments", "invoices"] {
            let told = shop.ask(&eul, path, "{}")?;
            assert!(told.arr("rows")?.is_empty(), "{path}");
        }
        for path in ["products", "addresses", "me"] {
            let told = shop.ask(&eul, path, "{}")?.to_string();
            for word in ["갑", "숨긴", SECRET, "가격표", "담당"] {
                assert!(!told.contains(word), "{path}: {word} in {told}");
            }
        }
        shop.end()?;
    }
    Ok(())
}

#[test]
fn what_cannot_be_read_is_refused() -> Res<()> {
    for mut shop in Shop::each()? {
        let (gap, mark) = (shop.gap.clone(), shop.mark.clone());
        let line =
            |quantity: &str| format!(r#"{{"lines":[{{"mark":"{mark}","quantity":{quantity}}}]}}"#);
        for (path, body) in [
            ("", "{}".to_string()),
            ("res.users", "{}".to_string()),
            ("orders/one", "{}".to_string()),
            ("orders/one", r#"{"mark":""}"#.to_string()),
            ("prices", r#"{"lines":[]}"#.to_string()),
            (
                "prices",
                r#"{"lines":[{"mark":1,"quantity":"x"}]}"#.to_string(),
            ),
            ("cart", line("0")),
            ("cart", line("-5")),
            ("cart", r#"{"cart":7,"lines":[]}"#.to_string()),
            ("products", r#"{"text":7}"#.to_string()),
        ] {
            let told = said(&shop.ask(&gap, path, &body));
            assert!(
                told.starts_with("404") || told.starts_with("422"),
                "{path} {body}: {told}"
            );
        }
        // Words that our own modules have for us stay here.
        let cart = shop.ask(&gap, "cart", &line("999999999999999"))?;
        let cart = cart.str("cart")?;
        let told = said(&shop.ask(&gap, "cart/total", &format!(r#"{{"cart":"{cart}"}}"#)));
        assert!(
            told.starts_with("200") || told.starts_with("409") || told.starts_with("503"),
            "{told}"
        );
        shop.end()?;
    }
    Ok(())
}
