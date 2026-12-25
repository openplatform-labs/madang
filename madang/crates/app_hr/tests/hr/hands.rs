//! What a user does with the screens.

use mbase::{Json, Res};
use mui::testing::Browser;

pub const OUT: &str = env!("CARGO_TARGET_TMPDIR");

pub fn text(browser: &Browser, surface: &str, path: &str) -> String {
    let found = browser.data(surface, path);
    found.as_str().unwrap_or("").to_string()
}

/// Presses the button of an action on a form.
pub fn run(browser: &mut Browser, action: &str) -> Res<()> {
    browser.press("main", &format!("run_{action}"), "action", &[])?;
    Ok(())
}

pub fn say(browser: &mut Browser, name: &str, value: &str) {
    browser.put("dialog", &format!("/answers/{name}"), Json::from(value));
}

pub fn submit(browser: &mut Browser, action: &str) -> Res<()> {
    browser.press("dialog", &format!("run_{action}"), "action", &[])?;
    Ok(())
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
