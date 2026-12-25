//! What people do with the screens.

use mbase::{Json, Res};
use mui::testing::Browser;

pub const OUT: &str = env!("CARGO_TARGET_TMPDIR");

pub fn record(id: i64) -> Json {
    Json::obj(vec![
        ("id", Json::from(id.to_string())),
        ("label", Json::from("-")),
    ])
}

/// Puts something into an input and leaves it.
pub fn fill(browser: &mut Browser, field: &str, value: Json) -> Res<()> {
    browser.put("main", &format!("/draft/{field}"), value);
    let input = browser.component("main", field).unwrap();
    if input.get("onChange").is_some() {
        browser.press("main", field, "onChange", &[])?;
    }
    Ok(())
}

/// Adds a line to the items as the browser does, with the cells that the table has for this.
pub fn add_line(browser: &mut Browser) -> Res<()> {
    let table = browser.component("main", "line_ids").unwrap();
    let cells = table.get("newLine").cloned().unwrap();
    let rows = browser.data("main", "/draft/line_ids");
    let mut rows = rows.as_arr().unwrap().to_vec();
    let id = format!("new_{}", rows.len());
    rows.push(Json::obj(vec![
        ("id", Json::from(id.as_str())),
        ("kind", Json::from("item")),
        ("cells", cells),
    ]));
    browser.put("main", "/draft/line_ids", Json::Arr(rows));
    let adds = [("row", id.as_str()), ("field", ""), ("op", "add")];
    browser.press("main", "line_ids", "onChange", &adds)?;
    Ok(())
}

pub fn fill_cell(browser: &mut Browser, row: usize, cell: &str, value: Json) -> Res<()> {
    let path = format!("/draft/line_ids/{row}");
    let id = words(browser, "main", &format!("{path}/id"));
    browser.put("main", &format!("{path}/cells/{cell}"), value);
    let adds = [("row", id.as_str()), ("field", cell), ("op", "set")];
    browser.press("main", "line_ids", "onChange", &adds)?;
    Ok(())
}

/// Presses a button of the main surface.
pub fn click(browser: &mut Browser, button: &str) -> Res<()> {
    browser.press("main", button, "action", &[])?;
    Ok(())
}

pub fn answer(browser: &mut Browser, name: &str, value: Json) {
    browser.put("dialog", &format!("/answers/{name}"), value);
}

pub fn submit(browser: &mut Browser, action: &str) -> Res<()> {
    browser.press("dialog", &format!("run_{action}"), "action", &[])?;
    Ok(())
}

/// The text at this path, or the words of a record there.
pub fn words(browser: &Browser, surface: &str, path: &str) -> String {
    let value = browser.data(surface, path);
    let label = value.get("label").and_then(Json::as_str);
    label.or(value.as_str()).unwrap_or("").to_string()
}

pub fn count(browser: &Browser, path: &str) -> usize {
    browser.data("main", path).as_arr().map_or(0, <[Json]>::len)
}
