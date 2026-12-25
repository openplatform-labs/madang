//! What people do on a form.

use mbase::{Json, Res};
use mui::testing::Browser;

pub fn record(id: i64) -> Json {
    Json::obj(vec![
        ("id", Json::from(id.to_string())),
        ("label", Json::from("")),
    ])
}

/// Puts something into an input and leaves it.
pub fn fill(browser: &mut Browser, field: &str, value: Json) -> Res<()> {
    browser.put("main", &format!("/draft/{field}"), value);
    let input = browser.component("main", field).unwrap();
    // Nothing follows from some of them.
    if input.get("onChange").is_some() {
        browser.press("main", field, "onChange", &[])?;
    }
    Ok(())
}

/// Adds a line to the table as the browser does, with the cells that the table has for this.
pub fn add_line(browser: &mut Browser, table: &str) -> Res<()> {
    let part = browser.component("main", table).unwrap();
    let cells = part.get("newLine").cloned().unwrap();
    let path = format!("/draft/{table}");
    let mut rows = browser.data("main", &path).as_arr().unwrap().to_vec();
    let id = format!("new_{}", rows.len());
    rows.push(Json::obj(vec![
        ("id", Json::from(id.as_str())),
        ("kind", Json::from("item")),
        ("cells", cells),
    ]));
    browser.put("main", &path, Json::Arr(rows));
    let adds = [("row", id.as_str()), ("field", ""), ("op", "add")];
    browser.press("main", table, "onChange", &adds)?;
    Ok(())
}

pub fn fill_cell(
    browser: &mut Browser,
    table: &str,
    row: usize,
    cell: &str,
    value: Json,
) -> Res<()> {
    let path = format!("/draft/{table}/{row}");
    let id = words(browser, &format!("{path}/id"));
    browser.put("main", &format!("{path}/cells/{cell}"), value);
    let adds = [("row", id.as_str()), ("field", cell), ("op", "set")];
    browser.press("main", table, "onChange", &adds)?;
    Ok(())
}

pub fn press(browser: &mut Browser, button: &str) -> Res<()> {
    browser.press("main", button, "action", &[])?;
    Ok(())
}

/// The text at this path, or the words of a record there.
pub fn words(browser: &Browser, path: &str) -> String {
    let value = browser.data("main", path);
    let label = value.get("label").and_then(Json::as_str);
    label.or(value.as_str()).unwrap_or("").to_string()
}

pub fn rows(browser: &Browser) -> Vec<Json> {
    let rows = browser.data("main", "/rows");
    rows.as_arr().unwrap_or(&[]).to_vec()
}
