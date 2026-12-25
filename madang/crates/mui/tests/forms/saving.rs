//! From the form into the database, once and only if nobody else was quicker.

use crate::deal::Office;
use crate::hands::{Hands, record};
use mbase::{Json, Res};
use mkernel::Value;

const LOOK: &str = "저장하지 못했습니다. 표시한 곳을 고쳐 주십시오.";

#[test]
fn a_new_order_is_saved_and_shown() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.starting()?;
    browser.write("title", "새것")?;
    browser.press_button("save")?;
    assert_eq!(browser.error("partner_id"), "'거래처'을(를) 입력하십시오.");
    // The mark says which value is missing, so the notice doesn't, nor does it name a record that isn't there yet.
    assert_eq!(browser.text("/notice"), LOOK);
    // The error stays while the partner is missing, and not longer.
    browser.write("title", "새 주문")?;
    assert_eq!(browser.error("partner_id"), "'거래처'을(를) 입력하십시오.");
    browser.fill("partner_id", record(office.kim, "김가네"))?;
    assert_eq!(
        (browser.error("partner_id"), browser.text("/notice")),
        (String::new(), String::new())
    );
    browser.press_button("save")?;
    assert_eq!(browser.notice(), "저장했습니다.");
    let order = *office.orders()?.last().unwrap();
    assert_eq!(
        browser.location(),
        format!("form/deal.order/{order}?from=deal.order")
    );
    assert_eq!(office.value(order, "title")?, Value::from("새 주문"));
    browser.save(env!("CARGO_TARGET_TMPDIR"), "form_new")
}

fn save(place: &str) -> Vec<Json> {
    let action = Json::obj(vec![
        ("name", Json::from("form.save")),
        ("surfaceId", Json::from("main")),
        ("sourceComponentId", Json::from("save")),
        ("timestamp", Json::from("2026-12-24T00:00:00Z")),
        ("context", Json::obj(vec![("here", Json::from(place))])),
    ]);
    vec![Json::obj(vec![
        ("version", Json::from("1.0")),
        ("action", action),
    ])]
}

#[test]
fn a_repeated_request_saves_once() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.starting()?;
    browser.fill("partner_id", record(office.kim, "김가네"))?;
    let message = save("form/deal.order/new?from=deal.order");
    let first = browser.post_as("again", message.clone())?;
    let second = browser.post_as("again", message)?;
    assert_eq!(first, second);
    assert_eq!(office.orders()?.len(), 2);
    Ok(())
}

#[test]
fn a_second_press_with_a_new_number_saves_once() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.starting()?;
    browser.fill("partner_id", record(office.kim, "김가네"))?;
    let form = browser.data("main", "");
    browser.press_button("save")?;
    let saved = browser.location();
    // The answer never came, so the browser still has the form.
    browser.go(&mui::place::Place::list("deal.order"))?;
    browser.press_button("new")?;
    browser.put("main", "", form.clone());
    browser.press_button("save")?;
    assert_eq!(browser.location(), saved);
    assert_eq!(office.orders()?.len(), 2);

    // With other content it is no repetition. It isn't lost, and it doesn't become a second order either.
    browser.go(&mui::place::Place::list("deal.order"))?;
    browser.press_button("new")?;
    browser.put("main", "", form);
    browser.put("main", "/draft/title", Json::from("다른 제목"));
    browser.press_button("save")?;
    assert_eq!(browser.draft("title"), "다른 제목");
    assert_eq!(
        browser.text("/notice"),
        "이 문서는 이미 저장되었습니다. 저장한 문서를 열어 고쳐 주십시오."
    );
    assert_eq!(office.orders()?.len(), 2);
    Ok(())
}

/// The program stopped right after it had saved, so the answer is lost and the session too. The form is still there after
/// the new login, and the user presses again.
#[test]
fn a_second_press_after_a_new_login_saves_once() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.starting()?;
    browser.fill("partner_id", record(office.kim, "김가네"))?;
    let form = browser.data("main", "");
    browser.press_button("save")?;
    let saved = browser.location();

    let mut later = office.starting()?;
    later.put("main", "", form.clone());
    later.press_button("save")?;
    assert_eq!(later.location(), saved);
    assert_eq!(office.orders()?.len(), 2);

    // The same with a button that saves on the way.
    let mut later = office.starting()?;
    later.put("main", "", form.clone());
    let here = later.location();
    let context = vec![
        ("here", Json::from(here)),
        ("action", Json::from("confirm")),
    ];
    later.act("record.action", Json::obj(context))?;
    assert_eq!(later.location(), saved);
    assert_eq!(office.orders()?.len(), 2);

    // It was saved, even if it has been deleted since.
    let order = *office.orders()?.last().unwrap();
    office.meanwhile(|tx| tx.delete("deal.order", &[order]))?;
    let mut later = office.starting()?;
    later.put("main", "", form);
    later.press_button("save")?;
    assert_eq!(later.location(), "list/deal.order");
    assert_eq!(office.orders()?.len(), 1);
    Ok(())
}

#[test]
fn a_change_that_was_saved_is_no_conflict_after_a_new_login() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    browser.write("title", "고친 제목")?;
    let form = browser.data("main", "");
    browser.press_button("save")?;
    let mut later = office.editing()?;
    later.put("main", "", form);
    later.press_button("save")?;
    assert_eq!(later.notice(), "저장했습니다.");
    assert_eq!(later.text("/notice"), "");
    Ok(())
}

#[test]
fn two_new_orders_are_two_orders() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.browser()?;
    for _ in 0..2 {
        browser.visit("form/deal.order/new")?;
        browser.fill("partner_id", record(office.kim, "김가네"))?;
        browser.press_button("save")?;
    }
    assert_eq!(office.orders()?.len(), 3);
    Ok(())
}

#[test]
fn nobody_overwrites_the_work_of_others() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    browser.write("title", "내 제목")?;
    office.meanwhile(|tx| tx.set("deal.order", office.order, "note", "남의 메모"))?;
    let conflict = "그사이 다른 사람이 이 내용을 고쳤습니다. 새로 불러온 뒤 다시 고쳐 주십시오.";
    browser.press_button("save")?;
    assert_eq!(browser.text("/notice"), conflict);
    assert_eq!(browser.draft("title"), "내 제목");
    browser.write("title", "내 제목 2")?;
    assert_eq!(
        (browser.text("/notice"), browser.draft("title")),
        (conflict.into(), "내 제목 2".into())
    );
    assert_eq!(office.value(office.order, "title")?, Value::from("첫 주문"));
    browser.press_button("discard")?;
    browser.press_button("edit")?;
    browser.write("title", "내 제목")?;
    browser.press_button("save")?;
    assert_eq!(office.value(office.order, "title")?, Value::from("내 제목"));
    assert_eq!(
        office.value(office.order, "note")?,
        Value::from("남의 메모")
    );
    Ok(())
}

#[test]
fn a_line_that_somebody_else_changed_is_a_conflict_too() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    let mut other = office.editing()?;
    other.write_cell(0, "qty", "5")?;
    other.press_button("save")?;
    assert_eq!(other.notice(), "저장했습니다.");
    browser.write_cell(0, "qty", "6")?;
    browser.press_button("save")?;
    assert!(
        browser.text("/notice").starts_with("그사이 다른 사람이"),
        "{}",
        browser.text("/notice")
    );
    Ok(())
}

#[test]
fn a_record_that_is_deleted_while_it_is_open() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    office.meanwhile(|tx| tx.delete("deal.order", &[office.order]))?;
    browser.write("title", "내 제목")?;
    let gone = "지워졌거나, 주소가 바뀌었거나, 볼 권한이 없습니다.";
    assert_eq!(
        (browser.text("/notice"), browser.draft("title")),
        (gone.into(), "내 제목".into())
    );
    browser.press_button("save")?;
    assert_eq!(
        (browser.text("/notice"), browser.draft("title")),
        (gone.into(), "내 제목".into())
    );
    // There is a way out.
    browser.press_button("discard")?;
    assert_eq!(browser.location(), "list/deal.order");

    let mut browser = office.browser()?;
    browser.go(&mui::place::Place::form("deal.order", Some(office.order)))?;
    assert_eq!(browser.text("/notice"), gone);
    Ok(())
}

#[test]
fn a_record_that_is_locked_while_it_is_open() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    browser.write("title", "내 제목")?;
    office.meanwhile(|tx| tx.set("deal.order", office.order, "state", "done"))?;
    browser.press_button("save")?;
    assert!(!browser.text("/notice").is_empty());
    assert_eq!(browser.draft("title"), "내 제목");
    browser.press_button("discard")?;
    assert!(browser.component("main", "edit").is_none());
    let here = Json::obj(vec![("here", Json::from("form/deal.order/1"))]);
    browser.act("form.edit", here)?;
    assert_eq!(browser.notice(), "지금 상태에서는 고칠 수 없습니다.");
    Ok(())
}

#[test]
fn a_name_that_stands_for_two_inputs_marks_neither() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    browser.write("date", "1999-12-31")?;
    browser.press_button("save")?;
    assert_eq!(browser.text("/notice"), "'날짜'가 너무 이릅니다.");
    assert_eq!(
        (browser.error("date"), browser.error("line_ids")),
        (String::new(), String::new())
    );
    Ok(())
}

#[test]
fn an_error_of_the_kernel_goes_to_its_input() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    browser.write("boxes", "101")?;
    assert_eq!(browser.error("boxes"), "");
    browser.press_button("save")?;
    assert_eq!(
        browser.error("boxes"),
        "'상자': 100개까지 실을 수 있습니다."
    );
    assert_eq!(browser.text("/notice"), LOOK, "it is said once");
    assert_eq!(browser.draft("boxes"), "101");
    browser.write("boxes", "100")?;
    assert_eq!(browser.error("boxes"), "");
    // A choice that has become impossible since the form was opened.
    browser.fill("partner_id", record(office.park, "박가네"))?;
    office.meanwhile(|tx| tx.set("deal.partner", office.park, "is_blocked", true))?;
    browser.press_button("save")?;
    assert!(
        browser.error("partner_id").contains("고를 수 없습니다"),
        "{}",
        browser.error("partner_id")
    );
    browser.fill("partner_id", record(office.kim, "김가네"))?;
    browser.press_button("save")?;
    assert_eq!(browser.notice(), "저장했습니다.");
    Ok(())
}

#[test]
fn a_form_survives_a_new_login() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.starting()?;
    browser.fill("partner_id", record(office.kim, "김가네"))?;
    browser.add_line("new_a", "item")?;
    let form = browser.data("main", "");
    let mut later = office.browser()?;
    later.visit("form/deal.order/new")?;
    later.put("main", "", form);
    later.write_cell(0, "name", "줄자")?;
    later.press_button("save")?;
    assert_eq!(later.notice(), "저장했습니다.");
    let order = *office.orders()?.last().unwrap();
    assert_eq!(office.names(order)?, ["줄자"]);
    Ok(())
}

#[test]
fn a_save_without_changes_changes_nothing() -> Res<()> {
    let office = Office::new()?;
    let before = office.value(office.order, "write_seq")?;
    let mut browser = office.editing()?;
    browser.press_button("save")?;
    assert_eq!(
        browser.location(),
        format!("form/deal.order/{}", office.order)
    );
    assert_eq!(office.value(office.order, "write_seq")?, before);
    Ok(())
}
