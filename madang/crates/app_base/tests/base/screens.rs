//! The screens with the program behind them.

use crate::setup::{find, shop};
use app_base::{PRODUCT_MANAGER, SYSTEM, USER};
use mbase::{Json, Res};
use mkernel::*;
use mui::testing::{Browser, HASH_ROUNDS, user};

/// What everybody may look at.
const LISTS: &[&str] = &[
    "res.partner",
    "res.partner.tag",
    "product.product",
    "product.template",
    "product.category",
    "product.attribute",
    "product.pricelist",
    "product.pricelist.item",
    "uom.uom",
    "res.currency.rate",
];
/// What only some may look at.
const GUARDED: &[&str] = &[
    "product.supplierinfo",
    "res.country",
    "res.currency",
    "res.users",
    "res.company",
    "res.groups",
    "ir.sequence",
    "ir.access",
];

fn text(browser: &Browser, path: &str) -> String {
    browser
        .data("main", path)
        .as_str()
        .unwrap_or("")
        .to_string()
}

fn rows(browser: &Browser) -> usize {
    browser.data("main", "/rows").as_arr().unwrap_or(&[]).len()
}

fn column(browser: &Browser, field: &str) -> Vec<String> {
    (0..rows(browser))
        .map(|row| text(browser, &format!("/rows/{row}/cells/{field}")))
        .collect()
}

#[test]
fn everybody_opens_the_lists_but_not_those_that_are_guarded() -> Res<()> {
    let app = shop()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let mut browser = Browser::of(&app, clerk)?;
    for list in LISTS {
        browser.visit(&format!("list/{list}"))?;
        assert!(rows(&browser) > 0, "{list} is empty");
        browser.save(env!("CARGO_TARGET_TMPDIR"), &format!("list_{list}"))?;
    }
    let boss = user(&app, "boss", &[PRODUCT_MANAGER])?;
    let mut boss = Browser::of(&app, boss)?;
    let door = app.admin();
    let root = user(&app, "root", &[SYSTEM])?;
    let mut root = Browser::of(&door, root)?;
    for list in GUARDED {
        let place = format!("list/{list}");
        browser.visit(&place)?;
        assert!(
            browser.component("main", "table").is_none(),
            "a clerk sees {list}"
        );
        // Costs belong to the business, and the rest to the administration.
        let (one, other) = if *list == "product.supplierinfo" {
            (&mut boss, &mut root)
        } else {
            (&mut root, &mut boss)
        };
        other.visit(&place)?;
        assert!(other.component("main", "table").is_none(), "{list}");
        one.visit(&place)?;
        assert!(rows(one) > 0, "{list} is empty");
        one.save(env!("CARGO_TARGET_TMPDIR"), &format!("list_{list}"))?;
    }
    Ok(())
}

#[test]
fn the_partners_can_be_told_apart() -> Res<()> {
    let app = shop()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let mut browser = Browser::of(&app, clerk)?;
    // At first the partners themselves, without their contacts.
    browser.visit("list/res.partner")?;
    assert!(column(&browser, "label").contains(&"이손님".to_string()));
    let has_contact = |browser: &Browser| {
        let names = column(browser, "label");
        names.iter().any(|name| name.contains("문가상"))
    };
    assert!(!has_contact(&browser));
    browser.visit("list/res.partner?facets=contact")?;
    assert!(has_contact(&browser));
    for (facet, expected) in [("top,customer", 10), ("top,vendor", 6)] {
        browser.visit(&format!("list/res.partner?facets={facet}"))?;
        assert_eq!(rows(&browser), expected, "{facet}");
    }
    Ok(())
}

#[test]
fn a_company_is_found_by_the_people_who_work_there() -> Res<()> {
    let app = shop()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let mut browser = Browser::of(&app, clerk)?;
    browser.visit("list/res.partner?q=문가상")?;
    let names = column(&browser, "label");
    assert!(
        matches!(names.as_slice(), [name] if !name.contains("문가상")),
        "{names:?}"
    );
    Ok(())
}

#[test]
fn the_price_check_explains_every_list() -> Res<()> {
    let app = shop()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let mut browser = Browser::of(&app, clerk)?;
    browser.visit("report/base.price_check")?;
    assert!(text(&browser, "/empty").contains("'상품'부터"));
    assert_eq!(rows(&browser), 0);
    let paper = find(&app, "product.product", field("code").eq("PAP-A4-75"))?;
    browser.visit(&format!(
        "report/base.price_check?product={paper}&quantity=50"
    ))?;
    let lists = [
        "기본 가격표",
        "도매 가격표",
        "우수 고객 가격표",
        "수출 가격표",
    ];
    assert_eq!(column(&browser, "c0"), lists);
    let prices = ["₩5,200", "₩4,580", "₩4,443", "$4.10"];
    assert_eq!(column(&browser, "c1"), prices);
    browser.save(env!("CARGO_TARGET_TMPDIR"), "report_price_check")
}

#[test]
fn people_find_their_own_account() -> Res<()> {
    let app = shop()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let mut browser = Browser::of(&app, clerk)?;
    let own = format!("form/res.users/{clerk}");
    // By the command line, and by the menu under their name.
    let words = vec![
        ("query", Json::from("비밀번호")),
        ("limit", Json::from(5i64)),
    ];
    let hits = browser.call("commandSearch", Json::obj(words))?;
    assert_eq!(
        hits.str("/0/id")
            .ok()
            .or(hits.path("/0/id").and_then(|id| id.as_str())),
        Some(own.as_str())
    );
    let account = |browser: &Browser| {
        browser
            .data("shell", "/account")
            .as_str()
            .map(str::to_string)
    };
    assert_eq!(account(&browser).as_deref(), Some(own.as_str()));
    browser.visit(&own)?;
    assert!(browser.component("main", "run_change_password").is_some());
    // Somebody else signs in above the open screen.
    let other = user(&app, "other", &[USER])?;
    browser.lose_session();
    browser.press("main", "run_change_password", "action", &[])?;
    let typed = [("login", "other"), ("password", "otherother")];
    browser.press("dialog", "card", "onLogin", &typed)?;
    assert_eq!(account(&browser), Some(format!("form/res.users/{other}")));
    Ok(())
}

#[test]
fn the_administrator_comes_in_once_the_program_has_set_a_password() -> Res<()> {
    let app = shop()?;
    let enter = |typed: &str| -> Res<bool> {
        let mut browser = Browser::new(&app);
        browser.start()?;
        let typed = [("login", "admin"), ("password", typed)];
        browser.press("main", "root", "onLogin", &typed)?;
        Ok(browser.has("shell"))
    };
    assert!(!enter("")? && !enter("admin")?);
    // As `API.md` tells the author of the program.
    let hash = mui::password::hash("beige-kettle-41", HASH_ROUNDS)?;
    app.run(&Ctx::system(), |tx| {
        let admin = tx.xid("base.admin")?;
        tx.set(app_base::user::MODEL, admin, "password", hash.as_str())
    })?;
    assert!(enter("beige-kettle-41")?);
    Ok(())
}

#[test]
fn a_card_on_the_board_of_products_changes_the_category() -> Res<()> {
    let app = shop()?;
    let product = find(&app, "product.product", field("type").eq("goods"))?;
    let read = || {
        app.run(&Ctx::system(), |tx| {
            tx.link("product.product", product, "category_id")
        })
    };
    let from = read()?.unwrap();
    let to = find(&app, "product.category", field("id").ne(from))?;
    let ways = [product, from, to].map(|id| id.to_string());
    let [card, from_column, to_column] = &ways;
    let adds = [
        ("id", card.as_str()),
        ("from", from_column),
        ("to", to_column),
        ("after", ""),
    ];
    let clerk = user(&app, "clerk", &[USER])?;
    let mut clerk = Browser::of(&app, clerk)?;
    clerk.visit("list/product.product?view=board")?;
    let board = clerk.component("main", "board").unwrap();
    assert!(board.get("onMove").is_none());
    let boss = user(&app, "boss", &[PRODUCT_MANAGER])?;
    let mut boss = Browser::of(&app, boss)?;
    boss.visit("list/product.product?view=board")?;
    boss.press("main", "board", "onMove", &adds)?;
    assert_eq!(read()?, Some(to));
    boss.save(env!("CARGO_TARGET_TMPDIR"), "board_products")?;
    boss.visit("list/product.product?view=chart")?;
    boss.save(env!("CARGO_TARGET_TMPDIR"), "chart_products")
}

#[test]
fn a_company_says_what_comes_after_saving() -> Res<()> {
    let app = shop()?;
    let boss = user(&app, "boss", &[SYSTEM])?;
    let admin = app.admin();
    let mut browser = Browser::of(&admin, boss)?;
    let is_shown = |browser: &Browser, section: &str| {
        let list = browser.component("main", "root")?.get("children")?.clone();
        Some(list.as_arr()?.iter().any(|id| id.as_str() == Some(section)))
    };
    browser.visit("form/res.company/new")?;
    assert_eq!(is_shown(&browser, "section_later"), Some(true));
    let company = find(&app, "res.company", field("id").gt(0))?;
    browser.visit(&format!("form/res.company/{company}"))?;
    assert_eq!(is_shown(&browser, "section_later"), Some(false));
    assert_eq!(is_shown(&browser, "section_address"), Some(true));
    Ok(())
}

#[test]
fn a_company_is_asked_for_where_there_are_several() -> Res<()> {
    let app = shop()?;
    let boss = user(&app, "boss", &[PRODUCT_MANAGER])?;
    let mut browser = Browser::of(&app, boss)?;
    let place = "form/product.pricelist/new";
    browser.visit(place)?;
    let is_asked = |browser: &Browser| {
        let input = browser.component("main", "company_id");
        input.is_some_and(|input| input.str("label").is_ok())
    };
    assert!(!is_asked(&browser));
    app.run(&Ctx::system(), |tx| {
        tx.create("res.company", vals! { "name" => "둘째가게" })
    })?;
    browser.visit(place)?;
    assert!(is_asked(&browser));
    Ok(())
}

#[test]
fn the_rules_are_in_words() -> Res<()> {
    let app = shop()?;
    let boss = user(&app, "boss", &[SYSTEM])?;
    let admin = app.admin();
    let mut browser = Browser::of(&admin, boss)?;
    browser.visit("list/ir.access?q=res.partner/")?;
    let words = column(&browser, "what");
    assert!(words.iter().any(|word| word == "거래처"), "{words:?}");
    let who = column(&browser, "who");
    for one in ["모두에게 거는 제한", "내부 사용자"] {
        assert!(who.iter().any(|it| it == one), "{who:?}");
    }
    let words = vec![
        ("query", Json::from("res.partner")),
        ("limit", Json::from(12)),
    ];
    let hits = browser.call("commandSearch", Json::obj(words))?;
    assert!(!hits.to_string().contains("form/ir.access"), "{hits}");
    Ok(())
}

#[test]
fn a_printed_page_says_who_the_company_is() -> Res<()> {
    let app = shop()?;
    let clerk = user(&app, "printer", &[USER])?;
    let mut browser = Browser::of(&app, clerk)?;
    let said = |browser: &Browser| browser.data("shell", "/letterhead").to_string();
    app.run(&Ctx::system(), |tx| {
        let company = tx.company().unwrap();
        let known =
            vals! { "business_number" => "", "representative" => "", "phone" => "", "email" => "" };
        tx.write("res.company", &[company], known)?;
        let known = vals! { "representative" => "구름이", "phone" => "02-0000-0000" };
        tx.write("res.company", &[company], known)
    })?;
    browser.visit("list/res.partner")?;
    let text = said(&browser);
    assert!(text.contains("대표자 구름이"), "{text}");
    assert!(text.contains("전화 02-0000-0000"), "{text}");
    // Nothing is said about what isn't known.
    assert!(!text.contains("사업자등록번호"), "{text}");
    Ok(())
}
