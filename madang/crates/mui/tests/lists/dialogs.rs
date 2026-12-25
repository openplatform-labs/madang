//! A list and what it opens: a form, and a dialog that an action needs first.

use crate::demo::*;
use mbase::Res;

#[test]
fn a_row_opens_its_form() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.stages?view=table")?;
    let id = demo.id("J2").to_string();
    browser.press("main", "table", "onOpen", &[("id", &id)])?;
    assert_eq!(
        browser.location(),
        format!("form/demo.job/{id}?from=demo.stages")
    );
    Ok(())
}

#[test]
fn a_dialog_runs_its_action_for_all_selected_rows() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job?sort=name.asc")?;
    let ids = [demo.id("J1").to_string(), demo.id("J3").to_string()];
    browser.put("main", "/list/selection", strings(&[&ids[0], &ids[1]]));
    browser.press("main", "send_away", "action", &[])?;
    assert_eq!(demo.text("J1", "state"), "draft");
    browser.press("dialog", "run_start", "action", &[])?;
    assert!(!browser.has("dialog"));
    let states = ["수리 중", "수리 중", "수리 중", "완료", "접수"];
    assert_eq!(column(&browser, "state"), states);
    assert_eq!(browser.location(), "list/demo.job?sort=name.asc");
    Ok(())
}

#[test]
fn a_dialog_is_not_opened_for_a_row_that_does_not_fit() -> Res<()> {
    let demo = Demo::new();
    demo.change("J1", mkernel::vals! { "state" => "lost" });
    let mut browser = demo.clerk();
    browser.visit("list/demo.job")?;
    let ids = [demo.id("J3").to_string(), demo.id("J1").to_string()];
    browser.put("main", "/list/selection", strings(&[&ids[0], &ids[1]]));
    browser.press("main", "send_away", "action", &[])?;
    assert!(!browser.has("dialog"));
    let text = "'J1'에는 지금 '보내기'을(를) 할 수 없습니다.";
    assert_eq!(browser.notice(), text);
    Ok(())
}
