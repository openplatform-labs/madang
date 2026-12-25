//! Numbers for documents.

use crate::shop::{Shop, day, order, refused};
use mbase::Error;
use mkernel::*;

#[test]
fn numbers_have_no_gaps_and_no_doubles() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    let mut names = Vec::new();
    for round in 0..12 {
        let result = shop.run(|tx| {
            let id = tx.create("shop.order", order(kim, &[(tea, 1)]))?;
            let lost = tx.attempt(|tx| {
                tx.create("shop.order", order(kim, &[(tea, 1)]))?;
                Err::<(), Error>(Error::Invalid("doch nicht".to_string()))
            });
            assert!(lost.is_err());
            if round % 3 == 0 {
                return Err(Error::Invalid("doch nicht".to_string()));
            }
            tx.text("shop.order", id, "name")
        });
        names.extend(result);
    }
    let want: Vec<String> = (1..=8).map(|number| format!("S{number:04}")).collect();
    assert_eq!(names, want);
}

#[test]
fn each_year_starts_again() {
    let mut shop = Shop::new().unwrap();
    let numbers = shop
        .run(|tx| {
            let mut numbers = Vec::new();
            for date in ["2025-12-31", "2026-01-01", "2025-12-30", "2026-02-01"] {
                numbers.push(tx.next_number("shop.bill", day(date))?);
            }
            Ok(numbers)
        })
        .unwrap();
    assert_eq!(
        numbers,
        [
            "B/2025/12/00001",
            "B/2026/01/00001",
            "B/2025/12/00002",
            "B/2026/02/00002"
        ]
    );
}

#[test]
fn a_company_can_have_its_own_numbers() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    let branch = shop
        .run(|tx| {
            let branch = tx.create("res.company", vals! { "name" => "분점" })?;
            let own = vals! { "name" => "분점", "code" => "shop.order", "prefix" => "Z-", "padding" => 1 };
            tx.create("ir.sequence", own.set("company_id", branch))?;
            Ok(branch)
        })
        .unwrap();
    shop.run(|tx| {
        let there = tx.create(
            "shop.order",
            order(kim, &[(tea, 1)]).set("company_id", branch),
        )?;
        let here = tx.create("shop.order", order(kim, &[(tea, 1)]))?;
        assert_eq!(tx.text("shop.order", there, "name")?, "Z-1");
        assert_eq!(tx.text("shop.order", here, "name")?, "S0001");
        assert_eq!(
            tx.in_company(Some(branch), |tx| tx.next_number("shop.order", tx.today()))?,
            "Z-2"
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_broken_rule_is_refused_where_it_is_made() {
    let mut shop = Shop::new().unwrap();
    let bad = |field: &'static str, value: Value| {
        move |tx: &mut Tx| {
            let sequence = tx.find("ir.sequence", Domain::All)?.unwrap_or(0);
            tx.write("ir.sequence", &[sequence], vals! { field => value })
        }
    };
    assert!(refused(shop.run(bad("prefix", "{jahr}".into()))).starts_with("invalid:"));
    assert!(refused(shop.run(bad("next", 0.into()))).starts_with("invalid:"));
    assert!(
        refused(shop.run(|tx| tx.next_number("shop.nothing", tx.today()))).starts_with("invalid:")
    );
}

#[test]
fn the_coming_number_can_be_told_without_using_it_up() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    let seen = shop.run(|tx| {
        let sequence = |tx: &mut Tx, code: &str| {
            let found = tx.find("ir.sequence", field("code").eq(code))?;
            found.ok_or(Error::Bug("no sequence".to_string()))
        };
        let (orders, bills) = (sequence(tx, "shop.order")?, sequence(tx, "shop.bill")?);
        let mut seen = vec![tx.coming_number(orders, day("2026-01-01"))?];
        seen.push(tx.coming_number(orders, day("2026-01-01"))?);
        let order = tx.create("shop.order", order(kim, &[(tea, 1)]))?;
        seen.push(tx.text("shop.order", order, "name")?);
        seen.push(tx.coming_number(orders, day("2026-01-01"))?);
        seen.push(tx.coming_number(bills, day("2026-01-01"))?);
        tx.next_number("shop.bill", day("2026-01-01"))?;
        seen.push(tx.coming_number(bills, day("2026-02-01"))?);
        seen.push(tx.coming_number(bills, day("2027-01-01"))?);
        Ok(seen)
    });
    let expected = [
        "S0001",
        "S0001",
        "S0001",
        "S0002",
        "B/2026/01/00001",
        "B/2026/02/00002",
        "B/2027/01/00001",
    ];
    assert_eq!(seen.unwrap(), expected);
}
