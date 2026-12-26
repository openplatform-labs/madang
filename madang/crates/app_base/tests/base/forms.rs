//! What people do on the forms.

use crate::setup::{find, shop};
use app_base::{PARTNER_MANAGER, PRODUCT_MANAGER, SYSTEM, USER};
use mbase::{Json, Res};
use mkernel::*;
use mui::place::Place;
use mui::testing::{Browser, user};

/// What the office fills in.
const FORMS: &[&str] = &[
    "res.partner",
    "res.partner.tag",
    "product.product",
    "product.template",
    "product.category",
    "product.attribute",
    "product.attribute.value",
    "product.option",
    "product.pricelist",
    "product.pricelist.item",
    "product.supplierinfo",
    "uom.uom",
];

/// What only the administration fills in.
const ADMIN_FORMS: &[&str] = &[
    "res.currency",
    "res.currency.rate",
    "res.country",
    "res.country.state",
    "res.company",
    "res.users",
    "res.groups",
    "ir.sequence",
    "ir.access",
];

fn boss(app: &mui::App) -> Res<Browser<'_>> {
    let boss = user(app, "boss", &[PARTNER_MANAGER, PRODUCT_MANAGER])?;
    Browser::of(app, boss)
}

/// At the administration.
fn root(admin: &mui::App) -> Res<Browser<'_>> {
    let root = user(admin, "root", &[SYSTEM])?;
    Browser::of(admin, root)
}

fn text(browser: &Browser, path: &str) -> String {
    browser
        .data("main", path)
        .as_str()
        .unwrap_or("")
        .to_string()
}

fn fill(browser: &mut Browser, field: &str, value: Json) -> Res<()> {
    browser.put("main", &format!("/draft/{field}"), value);
    browser.press("main", field, "onChange", &[])?;
    Ok(())
}

fn write(browser: &mut Browser, field: &str, value: &str) -> Res<()> {
    fill(browser, field, Json::from(value))
}

fn choose(browser: &mut Browser, field: &str, id: i64) -> Res<()> {
    let record = vec![
        ("id", Json::from(id.to_string())),
        ("label", Json::from("-")),
    ];
    fill(browser, field, Json::obj(record))
}

/// What a condition hides keeps its place as an empty notice.
fn has(browser: &Browser, component: &str) -> bool {
    let found = browser.component("main", component);
    found.is_some_and(|found| found.str("component").is_ok_and(|kind| kind != "Notice"))
}

#[test]
fn every_form_opens_to_read_to_edit_and_empty() -> Res<()> {
    let app = shop()?;
    let admin = app.admin();
    fill_in(&app, boss(&app)?, FORMS, "forms")?;
    fill_in(&app, root(&admin)?, ADMIN_FORMS, "forms_admin")
}

fn fill_in(app: &mui::App, mut browser: Browser, forms: &[&str], name: &str) -> Res<()> {
    for model in forms {
        let id = find(app, model, Domain::All)?;
        browser.go(&Place::form(model, Some(id)))?;
        assert!(has(&browser, "edit"), "{model}: {}", text(&browser, ""));
        browser.press("main", "edit", "action", &[])?;
        assert!(has(&browser, "save"), "{model}");
        if *model != "res.groups" {
            browser.go(&Place::form(model, None))?;
            assert!(has(&browser, "save"), "{model}");
        }
    }
    browser.save(env!("CARGO_TARGET_TMPDIR"), name)
}

#[test]
fn a_clerk_reads_and_does_not_edit() -> Res<()> {
    let app = shop()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let mut browser = Browser::of(&app, clerk)?;
    for model in ["res.partner", "product.product", "product.pricelist"] {
        let id = find(&app, model, Domain::All)?;
        browser.go(&Place::form(model, Some(id)))?;
        assert!(!has(&browser, "edit"), "{model}");
    }
    Ok(())
}

#[test]
fn a_new_partner_is_checked_and_gets_a_number() -> Res<()> {
    let app = shop()?;
    let mut browser = boss(&app)?;
    browser.go(&Place::form("res.partner", None))?;
    browser.press("main", "save", "action", &[])?;
    assert_ne!(text(&browser, "/errors/name"), "");
    write(&mut browser, "name", "새벽모의상회")?;
    write(&mut browser, "business_number", "0001234561")?;
    browser.press("main", "save", "action", &[])?;
    let refused = text(&browser, "/errors/business_number");
    assert!(refused.contains("사업자등록번호"), "{refused}");
    // It is written in one way as soon as the last digit fits.
    write(&mut browser, "business_number", "0001234560")?;
    let number = text(&browser, "/draft/business_number");
    assert_eq!(number, "000-12-34560");
    browser.press("main", "save", "action", &[])?;
    assert_eq!(text(&browser, "/facts/1/value"), "000-12-34560");
    let made = find(&app, "res.partner", field("name").eq("새벽모의상회"))?;
    app.run(&Ctx::system(), |tx| {
        assert_eq!(
            tx.text("res.partner", made, "business_number")?,
            "000-12-34560"
        );
        assert!(tx.text("res.partner", made, "code")?.starts_with('C'));
        assert_eq!(tx.text("res.partner", made, "country_id.code")?, "KR");
        Ok(())
    })
}

#[test]
fn a_contact_takes_the_address_of_its_company() -> Res<()> {
    let app = shop()?;
    let mut browser = boss(&app)?;
    let shop = find(&app, "res.partner", field("code").eq("DC05"))?;
    browser.go(&Place::form("res.partner", None))?;
    write(&mut browser, "name", "모의 담당")?;
    choose(&mut browser, "parent_id", shop)?;
    assert_eq!(text(&browser, "/draft/type"), "contact");
    assert_eq!(text(&browser, "/draft/street"), "물가길 21");
    // Only the company itself has a business number and terms.
    assert!(!has(&browser, "business_number"));
    browser.press("main", "save", "action", &[])?;
    assert_eq!(text(&browser, "/title"), "종이배모의디자인, 모의 담당");
    Ok(())
}

#[test]
fn options_typed_into_the_table_make_products() -> Res<()> {
    let app = shop()?;
    let mut browser = boss(&app)?;
    let values = app.run(&Ctx::system(), |tx| {
        let ink = field("attribute_id.name").eq("색");
        tx.search("product.attribute.value", ink)
    })?;
    browser.go(&Place::form("product.template", None))?;
    write(&mut browser, "name", "모의 색연필")?;
    write(&mut browser, "list_price", "900")?;
    let mut rows = Vec::new();
    for value in &values {
        let cell = Json::obj(vec![
            ("id", Json::from(value.to_string())),
            ("label", Json::from("-")),
        ]);
        let id = format!("new_{value}");
        rows.push(Json::obj(vec![
            ("id", Json::from(id.as_str())),
            ("kind", Json::from("item")),
            ("cells", Json::obj(vec![("value_id", cell)])),
        ]));
        browser.put("main", "/draft/option_ids", Json::Arr(rows.clone()));
        let adds = [("row", id.as_str()), ("field", ""), ("op", "add")];
        browser.press("main", "option_ids", "onChange", &adds)?;
    }
    browser.press("main", "save", "action", &[])?;
    assert_eq!(text(&browser, "/notice"), "");
    let products = browser.data("main", "/lines/variant_ids");
    assert_eq!(products.as_arr().unwrap_or(&[]).len(), 3);
    browser.save(env!("CARGO_TARGET_TMPDIR"), "form_options")
}

#[test]
fn a_price_rule_asks_only_for_what_it_needs() -> Res<()> {
    let app = shop()?;
    let mut browser = boss(&app)?;
    browser.go(&Place::form("product.pricelist.item", None))?;
    assert!(has(&browser, "price") && !has(&browser, "percent"));
    assert!(!has(&browser, "category_id"));
    write(&mut browser, "method", "discount")?;
    write(&mut browser, "scope", "category")?;
    assert!(!has(&browser, "price") && has(&browser, "percent"));
    assert!(has(&browser, "category_id") && has(&browser, "round"));
    write(&mut browser, "base", "pricelist")?;
    let look = "/look/required/base_pricelist_id";
    assert_eq!(browser.data("main", look), Json::Bool(true));
    Ok(())
}

#[test]
fn a_new_company_asks_for_its_address_once_it_has_a_partner() -> Res<()> {
    let app = shop()?;
    let admin = app.admin();
    let mut browser = root(&admin)?;
    browser.go(&Place::form("res.company", None))?;
    assert!(!has(&browser, "street"));
    write(&mut browser, "name", "둘째모의상사")?;
    browser.press("main", "save", "action", &[])?;
    browser.press("main", "edit", "action", &[])?;
    write(&mut browser, "street", "모의로 101")?;
    browser.press("main", "save", "action", &[])?;
    assert_eq!(text(&browser, "/shown/street"), "모의로 101");
    let partner = find(&app, "res.partner", field("name").eq("둘째모의상사"))?;
    app.run(&Ctx::system(), |tx| {
        assert_eq!(tx.text("res.partner", partner, "street")?, "모의로 101");
        Ok(())
    })
}

#[test]
fn people_change_their_own_password() -> Res<()> {
    let app = shop()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let mut browser = Browser::of(&app, clerk)?;
    browser.go(&Place::form("res.users", Some(clerk)))?;
    // Only an administrator can do it without the old one.
    assert!(!has(&browser, "run_reset_password"));
    browser.press("main", "run_change_password", "action", &[])?;
    browser.save(env!("CARGO_TARGET_TMPDIR"), "dialog_password")?;
    let answer = |browser: &mut Browser, current: &str| -> Res<()> {
        browser.put("dialog", "/answers/current", Json::from(current));
        browser.put("dialog", "/answers/password", Json::from("beige-kettle-41"));
        browser.press("dialog", "run_change_password", "action", &[])?;
        Ok(())
    };
    answer(&mut browser, "wrong")?;
    assert!(browser.has("dialog"));
    answer(&mut browser, "clerkclerk")?;
    assert!(!browser.has("dialog"));
    let admin = app.admin();
    let mut boss = root(&admin)?;
    boss.go(&Place::form("res.users", Some(clerk)))?;
    assert!(has(&boss, "run_reset_password") && !has(&boss, "run_change_password"));
    Ok(())
}

#[test]
fn only_a_saved_product_warns_of_another_unit() -> Res<()> {
    let app = shop()?;
    let mut browser = boss(&app)?;
    let product = find(&app, "product.product", field("type").eq("goods"))?;
    let hour = app.run(&Ctx::system(), |tx| tx.xid("base.unit/hour"))?;
    browser.go(&Place::form("product.product", None))?;
    assert_eq!(browser.notice(), "");
    for path in ["name", "type", "category_id", "unit_id"] {
        let mark = browser.data("main", &format!("/look/required/{path}"));
        assert_eq!(mark, Json::Bool(true), "{path}");
    }
    choose(&mut browser, "unit_id", hour)?;
    assert_eq!(browser.notice(), "");
    browser.go(&Place::form("product.product", Some(product)))?;
    browser.press("main", "edit", "action", &[])?;
    assert_eq!(browser.notice(), "");
    choose(&mut browser, "unit_id", hour)?;
    assert!(browser.notice().contains("새 단위로 바뀌지 않습니다"));
    Ok(())
}

#[test]
fn a_product_without_a_name_says_so_at_the_name() -> Res<()> {
    let app = shop()?;
    let mut browser = boss(&app)?;
    browser.go(&Place::form("product.product", None))?;
    browser.press("main", "save", "action", &[])?;
    assert_ne!(text(&browser, "/errors/name"), "");
    assert_ne!(text(&browser, "/notice"), "");
    write(&mut browser, "name", "모의 가위")?;
    assert_eq!(text(&browser, "/errors/name"), "");
    browser.press("main", "save", "action", &[])?;
    assert!(text(&browser, "/title").contains("모의 가위"));
    Ok(())
}

#[test]
fn a_new_product_takes_everything_at_once() -> Res<()> {
    let app = shop()?;
    let mut browser = boss(&app)?;
    browser.go(&Place::form("product.product", None))?;
    for (field, value) in [
        ("name", "가상 색연필"),
        ("barcode", "2000000007014"),
        ("list_price", "12500"),
        ("cost", "7300.5"),
        ("weight", "0.21"),
    ] {
        write(&mut browser, field, value)?;
        assert_eq!(text(&browser, &format!("/errors/{field}")), "", "{field}");
    }
    browser.press("main", "save", "action", &[])?;
    assert_eq!(text(&browser, "/shown/cost"), "7,300.5");
    let made = find(
        &app,
        "product.product",
        field("barcode").eq("2000000007014"),
    )?;
    app.run(&Ctx::system(), |tx| {
        assert_eq!(tx.text("product.product", made, "name")?, "가상 색연필");
        Ok(())
    })
}

#[test]
fn a_rule_without_its_target_marks_the_input() -> Res<()> {
    let app = shop()?;
    let mut browser = boss(&app)?;
    let list = find(&app, "product.pricelist", Domain::All)?;
    browser.go(&Place::form("product.pricelist.item", None))?;
    choose(&mut browser, "pricelist_id", list)?;
    for (scope, field) in [
        ("category", "category_id"),
        ("template", "template_id"),
        ("product", "product_id"),
    ] {
        write(&mut browser, "scope", scope)?;
        browser.press("main", "save", "action", &[])?;
        assert_ne!(text(&browser, &format!("/errors/{field}")), "", "{scope}");
    }
    Ok(())
}

#[test]
fn a_service_is_not_filed_among_the_goods() -> Res<()> {
    let app = shop()?;
    let mut browser = boss(&app)?;
    let category = |browser: &Browser| text(browser, "/draft/category_id/label");
    browser.visit("form/product.product/new")?;
    assert_eq!(category(&browser), "상품");
    write(&mut browser, "type", "service")?;
    assert_eq!(category(&browser), "서비스");
    write(&mut browser, "type", "goods")?;
    assert_eq!(category(&browser), "상품");

    // One that somebody chose stays.
    let own = find(&app, "product.category", field("name").eq("사무용품"))?;
    choose(&mut browser, "category_id", own)?;
    write(&mut browser, "type", "service")?;
    assert_eq!(
        browser.data("main", "/draft/category_id/id").as_str(),
        Some(own.to_string().as_str())
    );
    Ok(())
}

#[test]
fn a_group_says_what_it_does_when_it_is_chosen() -> Res<()> {
    let app = shop()?;
    let admin = app.admin();
    let mut browser = root(&admin)?;
    browser.visit("form/res.users/new")?;
    let input = browser.component("main", "group_ids");
    let source = input.as_ref().and_then(|it| it.get("source"));
    let args = vec![
        ("source", source.cloned().unwrap_or(Json::Null)),
        ("row", Json::from("")),
        ("query", Json::from("")),
        ("limit", Json::from(50)),
    ];
    let groups = browser.call("recordSearch", Json::obj(args))?;
    let groups = groups.as_arr().unwrap_or(&[]);
    assert!(!groups.is_empty());
    for group in groups {
        assert!(!group.str("detail")?.is_empty(), "{}", group.str("label")?);
    }
    Ok(())
}

/// Whoever tries one company after the other saves the address that the form shows in the end.
#[test]
fn a_contact_that_changes_the_company_on_the_form() -> Res<()> {
    let app = mui::testing::open(&[app_base::MODULE])?;
    let (person, with, without) = app.run(&Ctx::system(), |tx| {
        let company = |name: &str, street: &str| vals! { "name" => name, "type" => "company", "street" => street };
        let with = tx.create("res.partner", company("가상상사", "본사길 1"))?;
        let without = tx.create("res.partner", company("모의상사", ""))?;
        let vals = vals! { "name" => "김모의", "type" => "contact", "parent_id" => without, "street" => "집길 1" };
        Ok((tx.create("res.partner", vals)?, with, without))
    })?;
    let mut browser = boss(&app)?;
    browser.visit(&format!("form/res.partner/{person}"))?;
    browser.press("main", "edit", "action", &[])?;
    choose(&mut browser, "parent_id", with)?;
    assert_eq!(text(&browser, "/draft/street"), "본사길 1");
    choose(&mut browser, "parent_id", without)?;
    let shown = text(&browser, "/draft/street");
    browser.press("main", "save", "action", &[])?;
    let saved = app.run(&Ctx::system(), |tx| {
        tx.text("res.partner", person, "street")
    })?;
    assert_eq!(saved, shown, "{}", browser.notice());
    assert_eq!(saved, "");
    Ok(())
}
