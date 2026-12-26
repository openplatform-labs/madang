//! The buttons of a record.

use crate::deal::{MODULE, Office};
use crate::hands::{Hands, record};
use mbase::{Json, Res};
use mkernel::{Builder, Value, field, vals};
use mui::place::Place;
use mui::{Module, Screens};

#[test]
fn an_action_runs_and_shows_the_record() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    browser.press_button("run_confirm")?;
    assert_eq!(browser.notice(), "확정했습니다.");
    assert_eq!(browser.text("/badge/text"), "확정");
    assert!(browser.component("main", "run_confirm").is_none());
    Ok(())
}

#[test]
fn an_action_that_somebody_else_has_already_run() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    office.meanwhile(|tx| tx.set("deal.order", office.order, "state", "open"))?;
    browser.press_button("run_confirm")?;
    assert_eq!(
        browser.notice(),
        "'확정'은(는) 지금 할 수 없습니다. 문서의 상태를 확인하십시오."
    );
    // It shows what the record is like now.
    assert_eq!(browser.text("/badge/text"), "확정");
    assert!(browser.component("main", "run_confirm").is_none());
    assert!(browser.component("main", "run_finish").is_some());
    Ok(())
}

#[test]
fn a_double_press_runs_once() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    browser.press_button("run_copy")?;
    let copy = browser.location();
    assert_ne!(copy, format!("form/deal.order/{}", office.order));
    let context = Json::obj(vec![
        ("here", Json::from("form/deal.order/1")),
        ("action", Json::from("@copy")),
    ]);
    let action = Json::obj(vec![
        ("name", Json::from("record.action")),
        ("surfaceId", Json::from("main")),
        ("sourceComponentId", Json::from("run_copy")),
        ("timestamp", Json::from("2026-12-24T00:00:00Z")),
        ("context", context),
    ]);
    let message = vec![Json::obj(vec![
        ("version", Json::from("1.0")),
        ("action", action),
    ])];
    browser.post_as("twice", message.clone())?;
    browser.post_as("twice", message)?;
    assert_eq!(office.orders()?.len(), 3);
    Ok(())
}

#[test]
fn a_form_is_saved_before_its_action_runs() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    browser.write("title", "고친 제목")?;
    browser.press_button("run_confirm")?;
    assert_eq!(browser.notice(), "확정했습니다.");
    assert_eq!(
        office.value(office.order, "title")?,
        Value::from("고친 제목")
    );
    assert_eq!(office.value(office.order, "state")?, Value::from("open"));
    Ok(())
}

#[test]
fn if_the_action_fails_nothing_is_saved() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    browser.write("title", "고친 제목")?;
    browser.arrange(&[])?;
    browser.press_button("run_confirm")?;
    assert_eq!(
        browser.text("/notice"),
        "품목이 없는 주문은 확정할 수 없습니다."
    );
    assert_eq!(browser.draft("title"), "고친 제목");
    assert_eq!(office.value(office.order, "title")?, Value::from("첫 주문"));
    // The form isn't taken for a saved one.
    browser.press_button("save")?;
    assert_eq!(browser.notice(), "저장했습니다.");
    assert_eq!(
        office.value(office.order, "title")?,
        Value::from("고친 제목")
    );
    Ok(())
}

#[test]
fn wrong_inputs_stop_the_action_too() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    browser.write("boxes", "여럿")?;
    browser.press_button("run_confirm")?;
    assert_eq!(browser.error("boxes"), "숫자로 입력하십시오. 예: 1,000");
    assert_eq!(office.value(office.order, "state")?, Value::from("draft"));
    Ok(())
}

#[test]
fn the_state_line_moves_the_record() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    assert_eq!(browser.data("main", "/stages/3/off").as_bool(), Some(true));
    browser.press("main", "track", "onSelect", &[("value", "open")])?;
    assert_eq!(browser.text("/stage"), "open");
    browser.press("main", "track", "onSelect", &[("value", "flying")])?;
    assert_eq!(browser.notice(), "고를 수 없는 상태입니다.");
    assert_eq!(office.value(office.order, "state")?, Value::from("open"));
    Ok(())
}

#[test]
fn a_record_is_archived_restored_and_deleted() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    browser.press_button("run_archive")?;
    assert!(browser.component("main", "archived").is_some());
    assert!(browser.component("main", "run_archive").is_none());
    browser.press_button("run_restore")?;
    assert!(browser.component("main", "archived").is_none());
    browser.press_button("run_delete")?;
    assert_eq!(browser.notice(), "삭제했습니다.");
    assert_eq!(browser.location(), "list/deal.order");
    assert!(office.orders()?.is_empty());
    Ok(())
}

#[test]
fn what_the_rights_forbid_is_neither_shown_nor_done() -> Res<()> {
    let office = Office::new()?;
    office.meanwhile(|tx| tx.set("deal.order", office.order, "state", "open"))?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    // Only drafts can be deleted.
    assert!(browser.component("main", "run_delete").is_none());
    let run = |name: &str| {
        Json::obj(vec![
            ("here", Json::from("form/deal.order/1")),
            ("action", Json::from(name)),
        ])
    };
    for name in ["@delete", "@restore", "@fly", "hide_me", "nothing"] {
        browser.act("record.action", run(name))?;
        assert_eq!(browser.notice(), "이 문서에서는 할 수 없습니다.", "{name}");
    }
    let mut guest = mui::testing::Browser::of(&office.app, office.guest)?;
    guest.go(&Place::form("deal.order", Some(office.order)))?;
    assert!(guest.component("main", "edit").is_none());
    for name in ["@copy", "@archive"] {
        guest.act("record.action", run(name))?;
        assert_eq!(guest.notice(), "이 문서에서는 할 수 없습니다.", "{name}");
    }
    let here = Json::obj(vec![("here", Json::from("form/deal.order/1"))]);
    guest.act("form.edit", here)?;
    assert_eq!(guest.notice(), "이 문서를 고칠 권한이 없습니다.");
    assert_eq!(office.orders()?.len(), 1);
    Ok(())
}

#[test]
fn a_new_order_is_saved_by_its_first_action() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.starting()?;
    browser.fill("partner_id", record(office.kim, "김가네"))?;
    let context = Json::obj(vec![
        ("here", Json::from("form/deal.order/new")),
        ("action", Json::from("cancel")),
    ]);
    browser.act("record.action", context)?;
    let order = *office.orders()?.last().unwrap();
    assert_eq!(office.value(order, "state")?, Value::from("cancel"));
    assert_eq!(browser.location(), format!("form/deal.order/{order}"));
    Ok(())
}

#[test]
fn notes_go_into_the_history() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    browser.press(
        "main",
        "timeline",
        "onPost",
        &[("text", "  전화했습니다.  ")],
    )?;
    assert_eq!(browser.text("/log/0/text"), "전화했습니다.");
    assert_eq!(
        (browser.text("/log/0/author"), browser.text("/log/0/kind")),
        ("clerk".into(), "note".into())
    );
    browser.press("main", "timeline", "onPost", &[("text", " ")])?;
    assert_eq!(browser.notice(), "메모를 입력하십시오.");
    browser.press_button("edit")?;
    browser.write("title", "바뀐 제목")?;
    browser.press_button("save")?;
    // What has just been saved is there at once.
    assert_eq!(browser.text("/log/0/kind"), "change");
    assert_eq!(browser.text("/log/0/changes/0/label"), "제목");
    assert_eq!(browser.text("/log/0/changes/0/from"), "첫 주문");
    assert_eq!(browser.text("/log/0/changes/0/to"), "바뀐 제목");
    let entries = browser.data("main", "/log");
    assert_eq!(entries.as_arr().unwrap().len(), 3);
    Ok(())
}

#[test]
fn a_record_that_goes_to_somebody_else_is_left() -> Res<()> {
    let office = Office::new()?;
    let partner = office.meanwhile(|tx| tx.create("deal.partner", vals! { "name" => "이가네" }))?;
    let mut browser = mui::testing::Browser::of(&office.app, office.boss)?;
    browser.visit(&format!("form/deal.partner/{partner}?from=deal.partner"))?;
    browser.press_button("edit")?;
    browser.write("name", "비밀 거래처")?;
    browser.press_button("save")?;
    assert_eq!(
        browser.location(),
        format!("form/deal.partner/{partner}?from=deal.partner")
    );
    office.meanwhile(|tx| tx.set("deal.partner", partner, "is_secret", true))?;
    let mut clerk = office.browser()?;
    clerk.visit(&format!("form/deal.partner/{partner}"))?;
    assert_eq!(
        clerk.text("/notice"),
        "지워졌거나, 주소가 바뀌었거나, 볼 권한이 없습니다."
    );
    Ok(())
}

/// Some orders can't be confirmed, and one of them says so before anybody tries.
const RUSH_FIRST: Module = Module {
    models: |_: &mut Builder| Ok(()),
    screens: |s: &mut Screens| {
        s.change_form("deal.order", |form| {
            form.hide_when("confirm", field("is_rush").eq(false))
        });
    },
    admin: mui::no_screens,
};

#[test]
fn a_button_waits_for_its_condition() -> Res<()> {
    let office = Office::with(&[MODULE, RUSH_FIRST])?;
    let mut browser = office.browser()?;
    for is_rush in [false, true] {
        office.meanwhile(|tx| tx.set("deal.order", office.order, "is_rush", is_rush))?;
        browser.go(&Place::form("deal.order", Some(office.order)))?;
        let button = browser.component("main", "run_confirm");
        assert_eq!(button.is_some(), is_rush);
    }
    Ok(())
}
