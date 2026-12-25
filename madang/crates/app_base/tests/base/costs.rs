//! What things cost us is for those who need it, see `COST`.

use crate::setup::{find, shop};
use app_base::{COST, USER, product};
use mbase::{Error, Res};
use mkernel::*;
use mui::App;
use mui::testing::{Browser, user};

const PRICES: &str = "product.supplierinfo";

/// Looks for the cost of a product in every way that the screens and addresses offer.
fn places(product: i64, template: i64, price: i64) -> Vec<String> {
    vec![
        "list/product.product".to_string(),
        "list/product.product?q=PAP-A4-75&sort=cost.desc".to_string(),
        "list/product.product?group=cost".to_string(),
        format!("form/product.product/{product}"),
        format!("form/product.template/{template}"),
        format!("list/{PRICES}"),
        format!("form/{PRICES}/{price}"),
    ]
}

fn paper(app: &App) -> Res<[i64; 3]> {
    let paper = find(app, product::MODEL, field("code").eq("PAP-A4-75"))?;
    app.run(&Ctx::system(), |tx| {
        tx.set(product::MODEL, paper, "cost", 3_141)?;
        let template = tx.link(product::MODEL, paper, "template_id")?.unwrap_or(0);
        let price = tx.find(PRICES, field("template_id").eq(template))?;
        let price = price.unwrap_or(0);
        tx.set(PRICES, price, "price", 2_718)?;
        Ok([paper, template, price])
    })
}

/// Which of the two amounts somebody has been told.
fn told(app: &App, user: i64, [paper, template, price]: [i64; 3]) -> Res<[bool; 2]> {
    let mut browser = Browser::of(app, user)?;
    for place in places(paper, template, price) {
        browser.visit(&place)?;
    }
    let session = browser.session();
    Ok([["3,141", "3141"], ["2,718", "2718"]]
        .map(|amount| amount.iter().any(|text| session.contains(text))))
}

#[test]
fn only_who_may_know_the_costs_is_told() -> Res<()> {
    let app = shop()?;
    let ids = paper(&app)?;
    let clerk = user(&app, "clerk", &[USER])?;
    let buyer = user(&app, "buyer", &[COST])?;
    assert_eq!(told(&app, buyer, ids)?, [true, true]);
    assert_eq!(told(&app, clerk, ids)?, [false, false]);
    app.run(&Ctx::user(clerk), |tx| {
        let read = tx.dec(product::MODEL, ids[0], "cost");
        assert!(matches!(read, Err(Error::Access(_))), "{read:?}");
        let read = tx.dec(PRICES, ids[2], "price");
        assert!(read.is_err(), "{read:?}");
        Ok(())
    })
}

/// A price that starts from the cost is still given, but not how much is added.
#[test]
fn a_price_does_not_tell_the_cost() -> Res<()> {
    let app = shop()?;
    let [paper, ..] = paper(&app)?;
    let rule = find(
        &app,
        "product.pricelist.item",
        field("base").eq("cost").and(field("method").eq("markup")),
    )?;
    for (login, group, summary) in [
        ("clerk", USER, "원가 기준"),
        ("buyer", COST, "원가에서 45% 가산, 0.05 단위"),
    ] {
        let person = user(&app, login, &[group])?;
        let mut browser = Browser::of(&app, person)?;
        browser.visit(&format!("report/base.price_check?product={paper}"))?;
        let cell = |column: &str| browser.data("main", &format!("/rows/3/cells/{column}"));
        assert_eq!(cell("c0").as_str(), Some("수출 가격표"));
        assert_eq!(cell("c1").as_str(), Some("$3.30"));
        assert_eq!(cell("c4").as_str(), Some(summary));
        app.run(&Ctx::user(person), |tx| {
            let may = tx.may_record("product.pricelist.item", rule, Access::Read)?;
            assert_eq!(may, group == COST);
            Ok(())
        })?;
    }
    Ok(())
}
