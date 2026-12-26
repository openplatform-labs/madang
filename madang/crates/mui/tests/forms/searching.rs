//! What pickers offer.

use crate::deal::{MODULE, Office};
use crate::hands::{Hands, record};
use mbase::{Json, Res};
use mkernel::{Builder, field, many2one, this};
use mui::testing::Browser;
use mui::{LineField, Module, Screens};

fn hits(browser: &mut Browser, source: &str, row: &str, query: &str) -> Res<Vec<String>> {
    let args = Json::obj(vec![
        ("source", Json::from(source)),
        ("row", Json::from(row)),
        ("query", Json::from(query)),
        ("limit", Json::from(8)),
    ]);
    let found = browser.call("recordSearch", args)?;
    let labels = found.as_arr().unwrap_or(&[]).iter();
    Ok(labels
        .map(|hit| hit.str("label").unwrap().to_string())
        .collect())
}

fn source(browser: &Browser, input: &str) -> String {
    let input = browser.component("main", input).unwrap();
    input.str("source").unwrap().to_string()
}

#[test]
fn only_what_can_be_chosen_is_offered() -> Res<()> {
    let office = Office::new()?;
    office.meanwhile(|tx| {
        tx.set("deal.partner", office.park, "is_blocked", true)?;
        let hidden = mkernel::vals! { "name" => "숨은 거래처", "is_secret" => true };
        tx.create("deal.partner", hidden)
    })?;
    let mut browser = office.starting()?;
    let partner = source(&browser, "partner_id");
    assert_eq!(
        hits(&mut browser, &partner, "", "가네")?,
        ["김가네", "김가네 창고", "박가네 창고"]
    );
    assert!(hits(&mut browser, &partner, "", "숨은")?.is_empty());
    let mut boss = Browser::of(&office.app, office.boss)?;
    boss.visit("form/deal.order/new")?;
    assert_eq!(hits(&mut boss, &partner, "", "숨은")?, ["숨은 거래처"]);
    Ok(())
}

#[test]
fn the_whole_name_comes_before_longer_ones() -> Res<()> {
    let office = Office::new()?;
    office.meanwhile(|tx| tx.create("deal.partner", mkernel::vals! { "name" => "창고" }))?;
    let mut browser = office.starting()?;
    let partner = source(&browser, "partner_id");
    assert_eq!(
        hits(&mut browser, &partner, "", " 창고 ")?,
        ["창고", "김가네 창고", "박가네 창고"]
    );
    Ok(())
}

#[test]
fn a_limit_can_depend_on_what_is_typed() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.starting()?;
    let place = source(&browser, "place_id");
    assert_eq!(
        hits(&mut browser, &place, "", "창고")?,
        Vec::<String>::new()
    );
    browser.fill("partner_id", record(office.park, "박가네"))?;
    assert_eq!(hits(&mut browser, &place, "", "")?, ["박가네 창고"]);
    // The input may still be on its way.
    browser.put("main", "/draft/partner_id", record(office.kim, "김가네"));
    assert_eq!(hits(&mut browser, &place, "", "")?, ["김가네 창고"]);
    Ok(())
}

#[test]
fn lines_have_pickers_too() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    let table = browser.component("main", "line_ids").unwrap();
    let columns = table.get("columns").unwrap().as_arr().unwrap();
    let source = columns[0].str("source")?.to_string();
    assert_eq!(hits(&mut browser, &source, "1", "드")?, ["드릴"]);
    assert_eq!(hits(&mut browser, &source, "new_unknown", "")?, ["드릴"]);
    Ok(())
}

/// Lines that go to different places of the partner.
const SPLIT: Module = Module {
    models: |b: &mut Builder| {
        let of_partner = field("parent_id").eq(this("order_id.partner_id"));
        let place = many2one("받을 곳", "deal.partner").limit_to(of_partner);
        b.extend("deal.line").field("place_id", place).done()
    },
    screens: |s: &mut Screens| {
        s.change_form("deal.order", |form| {
            form.change_lines("line_ids", |lines| lines.column(LineField::new("place_id")))
        });
    },
    admin: mui::no_screens,
};

#[test]
fn the_limit_of_a_line_sees_the_unsaved_document() -> Res<()> {
    let office = Office::with(&[MODULE, SPLIT])?;
    let source = "deal.order/line_ids/place_id";
    let mut browser = office.starting()?;
    browser.fill("partner_id", record(office.park, "박가네"))?;
    browser.add_line("new_a", "item")?;
    assert_eq!(hits(&mut browser, source, "new_a", "")?, ["박가네 창고"]);

    let mut browser = office.editing()?;
    assert_eq!(hits(&mut browser, source, "1", "")?, ["김가네 창고"]);
    browser.fill("partner_id", record(office.park, "박가네"))?;
    assert_eq!(hits(&mut browser, source, "1", "")?, ["박가네 창고"]);
    Ok(())
}

#[test]
fn a_source_that_is_on_no_form_is_refused() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    for source in [
        "res.users/company_id",
        "deal.order/name",
        "deal.order/delivery_ids",
        "deal.order/line_ids/order_id",
        "deal.order/nothing",
        "dialog:deal.finish/boxes",
        "dialog:nothing/x",
        "report:nothing/x",
        "",
    ] {
        assert!(hits(&mut browser, source, "", "").is_err(), "{source}");
    }
    let mut guest = Browser::of(&office.app, office.guest)?;
    guest.visit("form/deal.order/1")?;
    for source in ["deal.order/partner_id", "deal.order/line_ids/product_id"] {
        let found = hits(&mut guest, source, "", "").unwrap_or_default();
        assert!(found.is_empty(), "{source}");
    }
    Ok(())
}

/// Partners with the same name in several towns.
const TOWNS: Module = Module {
    models: |_| Ok(()),
    screens: |s: &mut Screens| s.detail("deal.partner", "parent_id"),
    admin: mui::no_screens,
};

#[test]
fn a_model_can_say_more_than_its_names() -> Res<()> {
    let office = Office::with(&[MODULE, TOWNS])?;
    let mut browser = office.starting()?;
    let args = Json::obj(vec![
        ("source", Json::from(source(&browser, "partner_id"))),
        ("row", Json::from("")),
        ("query", Json::from("김가네")),
        ("limit", Json::from(8)),
    ]);
    let found = browser.call("recordSearch", args)?;
    let details: Vec<&str> = found
        .as_arr()
        .unwrap_or(&[])
        .iter()
        .map(|hit| hit.str("detail").unwrap_or(""))
        .collect();
    assert_eq!(details, ["", "김가네"]);
    Ok(())
}
