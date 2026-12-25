//! Inputs, and what the server makes of them while a form is open.

use crate::deal::Office;
use crate::hands::{Hands, record};
use mbase::{Json, Res};
use mkernel::{Value, vals};
use mui::place::Place;

#[test]
fn a_choice_fills_in_what_depends_on_it() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.starting()?;
    assert_eq!(browser.text("/title"), "새 주문");
    assert_eq!(browser.draft("date"), "2026-12-24");
    assert_eq!(browser.draft("currency_id"), "KRW");
    browser.write("title", "두 번째")?;
    browser.fill("partner_id", record(office.park, "아무 말"))?;
    // The name is the one of the record, whatever the browser says.
    assert_eq!(browser.draft("partner_id"), "박가네");
    assert_eq!(browser.draft("terms"), "말일");
    assert_eq!(browser.draft("title"), "두 번째");
    assert_eq!(browser.data("main", "/ui/dirty").as_bool(), Some(true));
    Ok(())
}

#[test]
fn what_was_typed_at_the_same_time_stays() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.starting()?;
    // The handler of the partner writes the terms.
    browser.put("main", "/draft/terms", Json::from("외상"));
    browser.fill("partner_id", record(office.park, "박가네"))?;
    assert_eq!(browser.draft("terms"), "외상");
    browser.fill("partner_id", record(office.kim, "김가네"))?;
    assert_eq!(browser.draft("terms"), "현금");
    Ok(())
}

#[test]
fn dates_and_numbers_as_people_type_them() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    for (typed, kept) in [
        ("2027-01-05", "2027-01-05"),
        ("2027. 1. 6.", "2027-01-06"),
        ("2027년 1월 7일", "2027-01-07"),
        ("1월 8일", "2026-01-08"),
        ("20270109", "2027-01-09"),
    ] {
        browser.write("date", typed)?;
        assert_eq!(
            (browser.draft("date"), browser.error("date")),
            (kept.into(), String::new())
        );
    }
    for (typed, kept) in [
        ("2026-12-31T18:05", "2026-12-31T18:05"),
        ("2026년 12월 30일 오후 6시 5분", "2026-12-30T18:05"),
        ("12/29 9:00", "2026-12-29T09:00"),
        ("", ""),
    ] {
        browser.write("due", typed)?;
        assert_eq!(
            (browser.draft("due"), browser.error("due")),
            (kept.into(), String::new())
        );
    }
    for (typed, kept) in [("12.5", "12.5"), ("７", "7"), ("1 %", "1"), ("", "0")] {
        browser.write("discount", typed)?;
        assert_eq!(
            (browser.draft("discount"), browser.error("discount")),
            (kept.into(), String::new())
        );
    }
    browser.write("boxes", "1,000")?;
    assert_eq!(browser.draft("boxes"), "1000");
    browser.write_cell(0, "price", "₩1,234.5")?;
    browser.write_cell(0, "day", "12월 25일")?;
    assert_eq!(browser.cell(0, "price"), "1234.5");
    assert_eq!(browser.cell(0, "day"), "2026-12-25");
    Ok(())
}

#[test]
fn what_cannot_be_read_stays_as_it_was_typed() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    for (field, typed, error) in [
        ("date", "내일", "날짜로 입력하십시오. 예: 2026-12-24"),
        ("date", "2026-02-30", "날짜로 입력하십시오. 예: 2026-12-24"),
        ("discount", "12a", "숫자로 입력하십시오. 예: 1,000"),
        (
            "discount",
            "1.005",
            "소수점 아래는 2자리까지 쓸 수 있습니다.",
        ),
        ("boxes", "1.5", "소수점 없이 입력하십시오."),
    ] {
        browser.write(field, typed)?;
        assert_eq!(browser.draft(field), typed);
        assert_eq!(browser.error(field), error, "{field}");
        // Another input doesn't take it away.
        browser.write("title", &format!("{field} {typed}"))?;
        assert_eq!(
            (browser.draft(field), browser.error(field)),
            (typed.into(), error.into())
        );
        browser.press_button("save")?;
        assert_eq!(browser.draft(field), typed);
        assert_eq!(
            browser.text("/notice"),
            "저장하지 못했습니다. 표시한 곳을 고쳐 주십시오."
        );
        browser.write(field, if field == "date" { "2026-12-01" } else { "3" })?;
        assert_eq!(browser.error(field), "");
        assert_eq!(browser.text("/notice"), "");
    }
    assert_eq!(office.value(office.order, "title")?, Value::from("첫 주문"));
    Ok(())
}

#[test]
fn an_error_of_a_handler_goes_to_its_input() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    // Two inputs at once; only one of them is refused.
    browser.put("main", "/draft/boxes", Json::from("7"));
    browser.write("title", "금지")?;
    assert_eq!(browser.error("title"), "이 제목은 쓸 수 없습니다.");
    assert_eq!(browser.draft("title"), "금지");
    assert_eq!(
        (browser.draft("boxes"), browser.error("boxes")),
        ("7".into(), String::new())
    );
    browser.write("title", "알림")?;
    assert_eq!(browser.error("title"), "");
    assert_eq!(browser.notice(), "제목을 확인하십시오.");
    browser.press_button("save")?;
    assert_eq!(office.value(office.order, "boxes")?, Value::Int(7));
    Ok(())
}

#[test]
fn conditions_show_and_hide_inputs_in_place() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    assert_eq!(browser.component_type("reason"), "Notice");
    assert_eq!(browser.component_type("section_rush"), "Notice");
    let messages = {
        browser.put("main", "/draft/is_rush", Json::Bool(true));
        browser.press("main", "is_rush", "onChange", &[])?
    };
    // The page isn't built anew, since that would take the focus away.
    assert!(
        messages
            .iter()
            .all(|message| message.get("createSurface").is_none())
    );
    assert!(
        messages
            .iter()
            .any(|message| message.get("updateComponents").is_some())
    );
    assert_eq!(browser.component_type("reason"), "InputField");
    assert_eq!(browser.component_type("section_rush"), "Section");
    assert_eq!(
        browser.data("main", "/look/required/reason").as_bool(),
        Some(true)
    );

    browser.press_button("save")?;
    assert_eq!(browser.error("reason"), "'급한 이유'을(를) 입력하십시오.");
    browser.write("reason", "행사")?;
    assert_eq!(browser.error("reason"), "");
    // What was typed comes back if somebody changes their mind.
    browser.fill("is_rush", Json::Bool(false))?;
    assert_eq!(browser.component_type("reason"), "Notice");
    browser.fill("is_rush", Json::Bool(true))?;
    assert_eq!(browser.draft("reason"), "행사");
    let messages = {
        browser.put("main", "/draft/title", Json::from("행사용"));
        browser.press("main", "title", "onChange", &[])?
    };
    assert!(
        messages
            .iter()
            .all(|message| message.get("updateComponents").is_none())
    );
    browser.press_button("save")?;
    assert_eq!(browser.notice(), "저장했습니다.");
    assert_eq!(office.value(office.order, "reason")?, Value::from("행사"));
    browser.save(env!("CARGO_TARGET_TMPDIR"), "form_conditions")
}

#[test]
fn amounts_follow_the_currency() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    assert_eq!(browser.text("/sums/0/value"), "₩2,000");
    browser.write_cell(0, "price", "1000.25")?;
    assert_eq!(browser.cell(0, "amount"), "1000");
    browser.fill("currency_id", record(office.dollar, "USD"))?;
    assert_eq!(browser.cell(0, "amount"), "1000.25");
    assert_eq!(browser.text("/sums/0/value"), "$2,000.25");
    let columns = browser.component("main", "line_ids").unwrap();
    let columns = columns.get("columns").unwrap().as_arr().unwrap();
    let amount = columns.iter().find(|it| it.str("field") == Ok("amount"));
    assert_eq!(amount.unwrap().int("digits")?, 2);
    Ok(())
}

#[test]
fn a_new_order_takes_the_defaults_of_its_list() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.browser()?;
    browser.visit("form/deal.order/new?from=deal.rush")?;
    assert_eq!(browser.draft("title"), "급한 주문");
    assert_eq!(browser.data("main", "/draft/is_rush").as_bool(), Some(true));
    browser.press_button("discard")?;
    assert_eq!(browser.location(), "list/deal.rush");
    assert_eq!(office.orders()?.len(), 1);
    Ok(())
}

#[test]
fn a_new_record_is_named_after_its_kind_unless_that_is_still_open() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.tag", None))?;
    assert_eq!(browser.text("/title"), "새 임시 꼬리표");
    browser.go(&Place::form("deal.delivery", None))?;
    assert_eq!(browser.draft("way"), "truck");
    assert_eq!(browser.text("/title"), "새 출고");
    Ok(())
}

#[test]
fn a_related_amount_has_the_currency_of_the_original() -> Res<()> {
    let office = Office::new()?;
    let delivery = office.meanwhile(|tx| {
        let vals = vals! { "currency_id" => office.dollar };
        tx.write("deal.order", &[office.order], vals)?;
        let vals = vals! { "name" => "출고 1", "order_id" => office.order };
        tx.create("deal.delivery", vals)
    })?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.delivery", Some(delivery)))?;
    assert_eq!(browser.text("/shown/order_total"), "$2,000.00");
    // The protocol takes no dots in the names of components.
    assert!(browser.component("main", "order_id_title").is_some());
    browser.press("main", "edit", "action", &[])?;
    assert_eq!(browser.text("/shown/order_total"), "$2,000.00");
    Ok(())
}

#[test]
fn what_is_written_once_is_closed_after_saving() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.delivery", None))?;
    browser.fill("order_id", record(office.order, "D1"))?;
    browser.write("name", "출고 1")?;
    browser.write("way", "post")?;
    assert_eq!(
        browser.data("main", "/look/readonly/way"),
        Json::Bool(false)
    );
    browser.press("main", "save", "action", &[])?;
    assert_eq!(browser.text("/shown/way"), "");
    browser.press("main", "edit", "action", &[])?;
    assert_eq!(browser.data("main", "/look/readonly/way"), Json::Bool(true));
    // A browser that sends another value all the same is told so.
    browser.put("main", "/draft/way", Json::from("truck"));
    browser.press("main", "save", "action", &[])?;
    assert!(browser.text("/notice").contains("운송"));
    assert_eq!(browser.draft("way"), "post");
    Ok(())
}
