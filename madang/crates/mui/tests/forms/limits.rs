//! Texts and tables that nobody would type. Each one would go to everybody who opens a list or a picker.

use crate::deal::{MODULE, Office};
use crate::hands::Hands;
use mbase::{Json, Res};
use mkernel::{Value, vals};
use mui::place::Place;
use mui::testing::Browser;

fn saved(browser: &Browser) -> bool {
    browser.component("main", "edit").is_some()
}

#[test]
fn a_text_has_a_longest_length() -> Res<()> {
    let office = Office::with(&[MODULE])?;
    let mut browser = office.editing()?;
    browser.put("main", "/draft/title", Json::from("가".repeat(1001)));
    browser.press_button("save")?;
    assert!(!saved(&browser));
    assert_eq!(browser.error("title"), "1,000자까지 쓸 수 있습니다.");
    // What was typed stays, so that it can be made shorter.
    assert_eq!(browser.draft("title").chars().count(), 1001);

    browser.put("main", "/draft/title", Json::from("가".repeat(1000)));
    browser.fill("is_rush", Json::Bool(true))?;
    browser.put("main", "/draft/reason", Json::from("재고"));
    browser.put("main", "/draft/note", Json::from("나".repeat(20_001)));
    browser.press_button("save")?;
    assert_eq!(browser.error("note"), "20,000자까지 쓸 수 있습니다.");
    browser.put("main", "/draft/note", Json::from("나".repeat(20_000)));
    browser.press_button("save")?;
    assert!(saved(&browser), "{}", browser.text("/notice"));
    Ok(())
}

#[test]
fn a_cell_has_one_too() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    browser.write_cell(0, "name", &"가".repeat(1001))?;
    assert_eq!(browser.cell_error(0, "name"), "1,000자까지 쓸 수 있습니다.");
    Ok(())
}

/// Marks that turn the writing around would do it to everything behind them, such as an amount.
#[test]
fn control_characters_are_left_out() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    let title = "가\u{0}나\u{1b}[31m\r\n다\t라\u{202e}마\u{2066}바\u{7f}";
    browser.write("title", title)?;
    assert_eq!(browser.draft("title"), "가나[31m 다 라마바");
    browser.fill("is_rush", Json::Bool(true))?;
    browser.write("reason", "재고")?;
    browser.write("note", "첫째\r\n\t둘째\u{7}\u{202e}\n")?;
    browser.press_button("save")?;
    let stored = |path: &str| office.value(office.order, path);
    assert_eq!(stored("title")?, Value::from("가나[31m 다 라마바"));
    assert_eq!(stored("note")?, Value::from("첫째\n\t둘째\n"));
    Ok(())
}

fn new_line(number: usize) -> Json {
    let cells = vec![("name", Json::from("못")), ("qty", Json::from("1"))];
    Json::obj(vec![
        ("id", Json::from(format!("new_{number}"))),
        ("kind", Json::from("item")),
        ("cells", Json::obj(cells)),
    ])
}

#[test]
fn a_document_has_a_largest_number_of_lines() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    let first = browser.data("main", "/draft/line_ids");
    let with = |count: usize| {
        let mut rows = first.as_arr().unwrap().to_vec();
        rows.extend((rows.len()..count).map(new_line));
        Json::Arr(rows)
    };
    browser.put("main", "/draft/line_ids", with(1_001));
    browser.press_button("save")?;
    assert!(!saved(&browser));
    assert_eq!(
        browser.text("/notice"),
        "'품목'은(는) 1,000줄까지 적을 수 있습니다. 문서를 나누어 주십시오."
    );
    assert_eq!(office.names(office.order)?.len(), 2);
    Ok(())
}

/// A document from elsewhere may have more, and it can still be corrected.
#[test]
fn a_longer_document_can_be_changed_but_not_grow() -> Res<()> {
    let office = Office::new()?;
    office.meanwhile(|tx| {
        for number in 0..1_010 {
            let line = vals! { "order_id" => office.order, "name" => format!("못 {number}") };
            tx.create("deal.line", line)?;
        }
        Ok(())
    })?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    browser.press("main", "edit", "action", &[])?;
    browser.write_cell(0, "name", "큰 망치")?;
    assert_eq!(browser.text("/notice"), "");
    browser.add_line("new_1", "item")?;
    assert!(browser.text("/notice").contains("1,000줄까지"));
    Ok(())
}
