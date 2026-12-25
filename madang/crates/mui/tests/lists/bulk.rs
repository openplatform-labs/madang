//! One action for several rows.

use crate::demo::*;
use mbase::Res;
use mkernel::*;
use mui::testing::Browser;

fn select(browser: &mut Browser, demo: &Demo, names: &[&str]) {
    let ids: Vec<String> = names.iter().map(|name| demo.id(name).to_string()).collect();
    let ids: Vec<&str> = ids.iter().map(|id| id.as_str()).collect();
    browser.put("main", "/list/selection", strings(&ids));
}

#[test]
fn an_action_runs_on_all_selected_rows() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job?sort=name.asc")?;
    select(&mut browser, &demo, &["J1", "J3", "J1"]);
    browser.press("main", "start", "action", &[])?;
    assert_eq!(browser.notice(), "수리 시작: 2건을 처리했습니다.");
    let states = ["수리 중", "수리 중", "수리 중", "완료", "접수"];
    assert_eq!(column(&browser, "state"), states);
    assert_eq!(browser.data("main", "/list/selection"), strings(&[]));
    browser.save(env!("CARGO_TARGET_TMPDIR"), "list_bulk")
}

#[test]
fn one_row_that_does_not_fit_stops_all() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job")?;
    select(&mut browser, &demo, &["J1", "J4"]);
    let before = browser.data("main", "/list/selection");
    browser.press("main", "start", "action", &[])?;
    assert!(browser.notice().contains("J4"), "{}", browser.notice());
    assert_eq!(demo.text("J1", "state"), "draft");
    // The user can take J4 out and try again.
    assert_eq!(browser.data("main", "/list/selection"), before);
    Ok(())
}

#[test]
fn rows_that_are_not_on_the_list_are_not_touched() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job")?;
    // Hidden from the clerk, left out by the list, and gone.
    for name in ["숨은 것", "없는 것"] {
        select(&mut browser, &demo, &["J1", name]);
        browser.press("main", "start", "action", &[])?;
        assert!(browser.notice().contains("더는 없는 것"), "{name}");
        assert_eq!(demo.text(name, "state"), "draft");
        assert_eq!(demo.text("J1", "state"), "draft");
        assert_eq!(browser.data("main", "/list/selection"), strings(&[]));
    }
    browser.put("main", "/list/selection", strings(&["424242"]));
    browser.press("main", "start", "action", &[])?;
    assert!(browser.notice().contains("더는 없는 것"));
    browser.put("main", "/list/selection", strings(&[]));
    browser.press("main", "start", "action", &[])?;
    assert_eq!(browser.notice(), "먼저 행을 고르십시오.");
    Ok(())
}

#[test]
fn only_the_actions_of_the_list_and_of_the_user_are_there() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job")?;
    assert!(browser.component("main", "start").is_some());
    assert!(browser.component("main", "finish").is_none());
    let mut boss = demo.boss();
    boss.visit("list/demo.job")?;
    assert!(boss.component("main", "finish").is_some());
    // Without any, there is nothing to select for.
    boss.visit("list/demo.partner")?;
    let table = boss.component("main", "table").unwrap();
    assert!(table.get("selectable").is_none());
    // A made up event: an action that exists but isn't one of the list, and one that the clerk may not run.
    browser.visit("list/demo.job")?;
    for (action, words) in [
        ("lose", "이 목록에서는 할 수 없는 일입니다."),
        ("gone", "이 목록에서는 할 수 없는 일입니다."),
        ("finish", "'수리 완료'을(를) 할 권한이 없습니다."),
    ] {
        let list = mbase::Json::obj(vec![(
            "selection",
            strings(&[demo.id("J2").to_string().as_str()]),
        )]);
        let context = mbase::Json::obj(vec![
            ("here", mbase::Json::from("list/demo.job")),
            ("list", list),
            ("action", mbase::Json::from(action)),
        ]);
        browser.act("record.action", context)?;
        assert_eq!(browser.notice(), words);
    }
    assert_eq!(demo.text("J2", "state"), "open");
    Ok(())
}

#[test]
fn a_changed_record_is_judged_by_what_it_is_now() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job")?;
    select(&mut browser, &demo, &["J1"]);
    // Somebody else is quicker.
    demo.change("J1", vals! { "state" => "lost" });
    browser.press("main", "start", "action", &[])?;
    assert!(
        browser.notice().contains("지금 상태에서"),
        "{}",
        browser.notice()
    );
    assert_eq!(demo.text("J1", "state"), "lost");
    Ok(())
}
