//! What a user does with the screens.

use mbase::{Json, Res};
use mui::testing::Browser;

pub const OUT: &str = env!("CARGO_TARGET_TMPDIR");

pub fn text(browser: &Browser, surface: &str, path: &str) -> String {
    let found = browser.data(surface, path);
    found.as_str().unwrap_or("").to_string()
}

/// The answer to an input that takes a record.
pub fn record(id: i64) -> Json {
    Json::obj(vec![
        ("id", Json::from(id.to_string())),
        ("label", Json::from("-")),
    ])
}

/// Presses the button of an action on a form.
pub fn run(browser: &mut Browser, action: &str) -> Res<()> {
    browser.press("main", &format!("run_{action}"), "action", &[])?;
    Ok(())
}

/// Presses the button of an action below a list with these rows selected.
pub fn run_rows(browser: &mut Browser, action: &str, ids: &[i64]) -> Res<()> {
    let ids = ids.iter().map(|id| Json::from(id.to_string())).collect();
    browser.put("main", "/list/selection", Json::Arr(ids));
    browser.press("main", action, "action", &[])?;
    Ok(())
}

/// Presses the button of an entry on the home screen.
pub fn run_queue(browser: &mut Browser, queue: &str, id: i64, action: &str) -> Res<()> {
    let context = Json::obj(vec![
        ("here", Json::from("home")),
        ("queue", Json::from(queue)),
        ("id", Json::from(id.to_string())),
        ("action", Json::from(action)),
    ]);
    browser.act("record.action", context)?;
    Ok(())
}

pub fn answer(browser: &mut Browser, name: &str, value: Json) {
    browser.put("dialog", &format!("/answers/{name}"), value);
}

pub fn say(browser: &mut Browser, name: &str, value: &str) {
    answer(browser, name, Json::from(value));
}

pub fn submit(browser: &mut Browser, action: &str) -> Res<()> {
    browser.press("dialog", &format!("run_{action}"), "action", &[])?;
    Ok(())
}

/// Drags a card from one column of the board to another.
pub fn drop_card(browser: &mut Browser, id: i64, from: i64, to: i64) -> Res<()> {
    let (id, from, to) = (id.to_string(), from.to_string(), to.to_string());
    let adds = [
        ("id", id.as_str()),
        ("from", from.as_str()),
        ("to", to.as_str()),
        ("after", ""),
    ];
    browser.press("main", "board", "onMove", &adds)?;
    Ok(())
}

/// The titles of the cards in each column, with the name of the column.
pub fn columns(browser: &Browser) -> Vec<(String, Vec<String>)> {
    let board = browser.data("main", "/board");
    let mut found = Vec::new();
    for column in board.as_arr().unwrap_or(&[]) {
        let cards = column.arr("cards").unwrap().iter();
        let titles = cards.map(|card| card.str("title").unwrap().to_string());
        found.push((column.str("label").unwrap().to_string(), titles.collect()));
    }
    found
}

pub fn column(browser: &Browser, name: &str) -> Vec<String> {
    let columns = columns(browser).into_iter();
    let mut found = columns.filter(|(label, _)| label == name);
    found.next().map(|(_, cards)| cards).unwrap_or_default()
}

/// One field of all rows of a list.
pub fn cells(browser: &Browser, field: &str) -> Vec<String> {
    let rows = browser.data("main", "/rows");
    let rows = rows.as_arr().unwrap_or(&[]).iter();
    rows.map(|row| {
        let cell = row.path(&format!("/cells/{field}"));
        let text = cell.and_then(|cell| cell.as_str());
        text.unwrap_or("").to_string()
    })
    .collect()
}

pub fn found(browser: &mut Browser, function: &str, args: Vec<(&str, Json)>) -> Res<Vec<String>> {
    let hits = browser.call(function, Json::obj(args))?;
    let hits = hits.as_arr().unwrap_or(&[]).iter();
    Ok(hits
        .map(|hit| hit.str("label").unwrap().to_string())
        .collect())
}
