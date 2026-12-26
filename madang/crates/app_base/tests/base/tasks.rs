//! Whole tasks of an office, from the first screen to the last.

use crate::setup::{dec, find, shop};
use app_base::pricelist::{Want, price};
use app_base::{PARTNER_MANAGER, PRODUCT_MANAGER, SYSTEM};
use mbase::{Json, Res};
use mkernel::*;
use mui::place::Place;
use mui::testing::{Browser, user};

fn manager(app: &mui::App) -> Res<Browser<'_>> {
    let manager = user(app, "manager", &[PRODUCT_MANAGER])?;
    Browser::of(app, manager)
}

fn text(browser: &Browser, path: &str) -> String {
    browser
        .data("main", path)
        .as_str()
        .unwrap_or("")
        .to_string()
}

fn write(browser: &mut Browser, field: &str, value: &str) -> Res<()> {
    browser.put("main", &format!("/draft/{field}"), Json::from(value));
    browser.press("main", field, "onChange", &[])?;
    Ok(())
}

fn record(id: i64) -> Json {
    Json::obj(vec![
        ("id", Json::from(id.to_string())),
        ("label", Json::from("-")),
    ])
}

#[test]
fn a_new_product_gets_its_vendor_price_on_the_same_form() -> Res<()> {
    let app = shop()?;
    let vendor = find(&app, "res.partner", field("code").eq("DV02"))?;
    let mut browser = manager(&app)?;
    browser.go(&Place::form("product.product", None))?;
    write(&mut browser, "name", "가상 색연필")?;
    write(&mut browser, "list_price", "12500")?;
    let line = Json::obj(vec![
        ("id", Json::from("new_1")),
        ("kind", Json::from("item")),
        (
            "cells",
            Json::obj(vec![
                ("partner_id", record(vendor)),
                ("price", Json::from("7300")),
            ]),
        ),
    ]);
    browser.put("main", "/draft/vendor_price_ids", Json::Arr(vec![line]));
    let adds = [("row", "new_1"), ("field", ""), ("op", "add")];
    browser.press("main", "vendor_price_ids", "onChange", &adds)?;
    browser.press("main", "save", "action", &[])?;
    assert_eq!(text(&browser, "/notice"), "");
    let made = find(
        &app,
        "product.product",
        field("template_id.name").eq("가상 색연필"),
    )?;
    app.run(&Ctx::system(), |tx| {
        let own = tx.link("product.product", made, "template_id")?;
        let prices = tx.search("product.supplierinfo", field("template_id").eq(own))?;
        assert_eq!(prices.len(), 1);
        for id in prices {
            assert_eq!(tx.dec("product.supplierinfo", id, "price")?, dec("7300")?);
            assert_eq!(tx.text("product.supplierinfo", id, "unit_id.name")?, "개");
        }
        Ok(())
    })?;
    browser.save(env!("CARGO_TARGET_TMPDIR"), "task_new_product")
}

#[test]
fn a_price_list_gets_a_rule_without_leaving_it() -> Res<()> {
    let app = shop()?;
    let list = find(&app, "product.pricelist", field("name").eq("도매 가격표"))?;
    let paper = find(&app, "product.product", field("code").eq("PAP-A4-80"))?;
    let mut browser = manager(&app)?;
    browser.go(&Place::form("product.pricelist", Some(list)))?;
    let rules = |browser: &Browser| {
        let lines = browser.data("main", "/lines/rule_ids");
        lines.as_arr().unwrap_or(&[]).len()
    };
    let before = rules(&browser);
    browser.press("main", "run_add_rule", "action", &[])?;
    browser.put("dialog", "/answers/product", record(paper));
    // Neither a price nor a discount, and then both.
    for percent in ["", "5"] {
        browser.put("dialog", "/answers/percent", Json::from(percent));
        browser.press("dialog", "run_add_rule", "action", &[])?;
        assert!(browser.has("dialog"), "{percent}");
        browser.put("dialog", "/answers/price", Json::from("5100"));
    }
    browser.put("dialog", "/answers/percent", Json::from(""));
    browser.put("dialog", "/answers/quantity", Json::from("20"));
    browser.press("dialog", "run_add_rule", "action", &[])?;
    assert!(!browser.has("dialog"));
    assert_eq!(rules(&browser), before + 1);
    app.run(&Ctx::system(), |tx| {
        for (quantity, expected) in [("19", "5390"), ("20", "5100")] {
            let want = Want {
                product: paper,
                quantity: dec(quantity)?,
                unit: tx.link("product.product", paper, "unit_id")?.unwrap_or(0),
                date: tx.today(),
                options: Vec::new(),
            };
            assert_eq!(price(tx, Some(list), &want)?.price, dec(expected)?);
        }
        Ok(())
    })
}

#[test]
fn what_is_missing_on_a_fresh_start_stands_on_the_home_screen() -> Res<()> {
    let app = mui::testing::open(&[app_base::MODULE])?;
    let boss = user(&app, "boss", &[SYSTEM, PARTNER_MANAGER, PRODUCT_MANAGER])?;
    let admin = app.admin();
    let mut browser = Browser::of(&admin, boss)?;
    browser.visit("home")?;
    let leads = |browser: &Browser, id: &str| text(browser, &format!("/stats/{id}/location"));
    assert!(leads(&browser, "base.company").starts_with("form/res.company/"));
    let browser = Browser::of(&app, boss)?;
    assert_eq!(leads(&browser, "base.company"), "");
    assert_eq!(leads(&browser, "base.partners"), "form/res.partner/new");
    assert_eq!(leads(&browser, "base.products"), "form/product.product/new");
    let app = shop()?;
    let boss = user(&app, "boss", &[SYSTEM, PARTNER_MANAGER, PRODUCT_MANAGER])?;
    let admin = app.admin();
    let mut browser = Browser::of(&admin, boss)?;
    browser.visit("home")?;
    for id in ["base.company", "base.partners", "base.products"] {
        assert_eq!(leads(&browser, id), "", "{id}");
    }
    Ok(())
}
