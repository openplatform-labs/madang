//! The lines of an order while it is edited.

use crate::deal::{MODULE, Office};
use crate::hands::{Hands, record};
use mbase::platform::now_millis;
use mbase::{Dec, Error, Json, Res};
use mkernel::{Cmd, Value, field, vals};
use mui::place::Place;
use mui::testing::Browser;
use mui::{Module, Screens};

#[test]
fn a_new_line_keeps_its_id_until_it_is_saved() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    browser.add_line("new_a_1", "item")?;
    assert_eq!(browser.cell(2, "qty"), "1");
    browser.fill_cell(2, "product_id", record(office.drill, "드릴"))?;
    assert_eq!(browser.cell(2, "name"), "드릴");
    assert_eq!(browser.cell(2, "amount"), "5000");
    browser.write_cell(2, "qty", "3")?;
    browser.write("title", "바꿈")?;
    assert_eq!(browser.rows(), ["1", "2", "new_a_1"]);
    assert_eq!(browser.cell(2, "amount"), "15000");
    assert_eq!(browser.text("/sums/0/value"), "₩17,000");
    browser.press_button("save")?;
    assert_eq!(browser.notice(), "저장했습니다.");
    assert_eq!(office.names(office.order)?, ["망치", "못", "드릴"]);
    browser.save(env!("CARGO_TARGET_TMPDIR"), "form_lines")
}

#[test]
fn several_new_lines_in_one_request() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.starting()?;
    browser.fill("partner_id", record(office.kim, "김가네"))?;
    let rows = browser.data("main", "/draft/line_ids");
    let mut rows = rows.as_arr().unwrap().to_vec();
    for (id, name) in [("new_x_1", "가"), ("new_x_2", "나"), ("new_x_3", "다")] {
        let cells = Json::obj(vec![("name", Json::from(name))]);
        rows.push(Json::obj(vec![("id", Json::from(id)), ("cells", cells)]));
    }
    browser.put("main", "/draft/line_ids", Json::Arr(rows));
    browser.press_button("save")?;
    let order = *office.orders()?.last().unwrap();
    assert_eq!(office.names(order)?, ["가", "나", "다"]);
    Ok(())
}

#[test]
fn headings_and_notes_are_lines_too() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    browser.add_line("new_s", "section")?;
    assert_eq!(browser.text("/draft/line_ids/2/kind"), "section");
    browser.write_cell(2, "name", "추가 품목")?;
    browser.add_line("new_n", "note")?;
    browser.write_cell(3, "name", "별도 포장")?;
    browser.arrange(&[2, 0, 3, 1])?;
    // They have only words, and a heading the sum below it.
    assert_eq!(browser.cell(0, "amount"), "2000");
    let note = browser.data("main", "/draft/line_ids/2/cells");
    assert_eq!(note.as_obj().unwrap().len(), 1);
    browser.arrange(&[1, 3, 0, 2])?;
    assert_eq!(browser.cell(2, "amount"), "0");
    browser.press_button("save")?;
    let kinds = office.meanwhile(|tx| {
        let lines = tx.links("deal.order", office.order, "line_ids")?;
        tx.read("deal.line", &lines, &["kind", "name"])
    })?;
    assert_eq!(kinds[2], [Value::from("section"), Value::from("추가 품목")]);
    assert_eq!(kinds[3], [Value::from("note"), Value::from("별도 포장")]);
    let reading = browser.data("main", "/lines/line_ids/2/kind");
    assert_eq!(reading.as_str(), Some("section"));
    Ok(())
}

#[test]
fn lines_are_moved_and_removed() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    browser.add_line("new_a", "item")?;
    browser.write_cell(2, "name", "줄자")?;
    browser.arrange(&[2, 0, 1])?;
    assert_eq!(browser.rows(), ["new_a", "1", "2"]);
    // An answer to something else leaves the order alone.
    browser.write("title", "순서")?;
    assert_eq!(browser.rows(), ["new_a", "1", "2"]);
    browser.arrange(&[0, 2])?;
    browser.press_button("save")?;
    assert_eq!(office.names(office.order)?, ["줄자", "못"]);

    browser.press_button("edit")?;
    browser.arrange(&[1, 0])?;
    browser.press_button("save")?;
    assert_eq!(office.names(office.order)?, ["못", "줄자"]);
    Ok(())
}

#[test]
fn a_new_line_that_is_removed_again_leaves_nothing() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    browser.add_line("new_a", "item")?;
    browser.write_cell(2, "name", "가")?;
    browser.add_line("new_b", "item")?;
    browser.write_cell(3, "name", "나")?;
    browser.arrange(&[0, 1, 3])?;
    assert_eq!(browser.rows(), ["1", "2", "new_b"]);
    browser.write_cell(2, "qty", "5")?;
    browser.add_line("new_c", "item")?;
    browser.write_cell(3, "name", "다")?;
    assert_eq!(browser.cell(2, "name"), "나");
    browser.press_button("save")?;
    assert_eq!(office.names(office.order)?, ["망치", "못", "나", "다"]);
    Ok(())
}

#[test]
fn a_line_that_a_handler_makes_is_like_the_others() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    browser.add_line("new_a", "item")?;
    browser.write_cell(2, "name", "가")?;
    browser.write("title", "세트")?;
    assert_eq!(browser.rows().len(), 4);
    let made = browser.rows()[3].clone();
    browser.add_line("new_b", "item")?;
    browser.write_cell(4, "name", "나")?;
    assert_eq!(browser.rows(), ["1", "2", "new_a", made.as_str(), "new_b"]);
    assert_eq!(browser.cell(3, "name"), "사은품");
    browser.write_cell(3, "name", "덤")?;
    browser.press_button("save")?;
    assert_eq!(
        office.names(office.order)?,
        ["망치", "못", "가", "덤", "나"]
    );
    Ok(())
}

#[test]
fn an_error_stays_with_its_cell() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    browser.add_line("new_a", "item")?;
    browser.write_cell(2, "qty", "많이")?;
    assert_eq!(browser.cell(2, "qty"), "많이");
    assert_eq!(
        browser.cell_error(2, "qty"),
        "숫자로 입력하십시오. 예: 1,000"
    );
    browser.arrange(&[2, 0, 1])?;
    assert_eq!(browser.cell(0, "qty"), "많이");
    browser.press_button("save")?;
    assert_eq!(
        browser.cell_error(0, "qty"),
        "숫자로 입력하십시오. 예: 1,000"
    );
    browser.write_cell(0, "qty", "2")?;
    assert_eq!(browser.cell_error(0, "qty"), "");
    browser.press_button("save")?;
    assert_eq!(browser.cell_error(0, "name"), "'내용'을(를) 입력하십시오.");
    browser.write_cell(0, "qty", "3")?;
    assert_eq!(browser.cell_error(0, "name"), "'내용'을(를) 입력하십시오.");
    browser.write_cell(0, "name", "줄자")?;
    assert_eq!(browser.cell_error(0, "name"), "");
    assert_eq!(browser.text("/notice"), "");
    browser.press_button("save")?;
    assert_eq!(office.names(office.order)?, ["줄자", "망치", "못"]);
    browser.save(env!("CARGO_TARGET_TMPDIR"), "form_cell_errors")
}

/// A module asks for a value that its field alone doesn't.
#[test]
fn what_a_line_lacks_is_marked_in_that_line() -> Res<()> {
    let asks = Module {
        models: |b| {
            b.extend("deal.line")
                .constraint(&["product_id", "qty"], |tx, ids| {
                    for id in ids {
                        let has_product = tx.link("deal.line", *id, "product_id")?.is_some();
                        if !has_product && tx.dec("deal.line", *id, "qty")?.eq(&Dec::from(7)) {
                            let text = "'상품'을 고르십시오.";
                            return Err(Error::Invalid(text.to_string()));
                        }
                    }
                    Ok(())
                })
                .done()
        },
        screens: |_| (),
        admin: mui::no_screens,
    };
    let office = Office::with(&[MODULE, asks])?;
    let mut browser = office.editing()?;
    browser.fill_cell(0, "product_id", record(office.drill, "드릴"))?;
    browser.write_cell(1, "qty", "7")?;
    browser.press_button("save")?;
    assert_eq!(browser.cell_error(1, "product_id"), "'상품'을 고르십시오.");
    assert_eq!(browser.cell_error(0, "product_id"), "");
    assert_eq!(browser.error("line_ids"), "", "said once");
    browser.fill_cell(1, "product_id", record(office.drill, "드릴"))?;
    assert_eq!(browser.cell_error(1, "product_id"), "");

    // Two lines lack one, and the message doesn't tell which it means.
    let mut browser = office.editing()?;
    browser.write_cell(0, "qty", "7")?;
    browser.press_button("save")?;
    assert_eq!(browser.cell_error(0, "product_id"), "");
    assert_eq!(browser.error("line_ids"), "'상품'을 고르십시오.");
    Ok(())
}

#[test]
fn a_line_that_nobody_filled_in_is_left_out() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.editing()?;
    browser.add_line("new_a", "item")?;
    browser.press_button("save")?;
    assert_eq!(browser.notice(), "저장했습니다.");
    assert_eq!(office.names(office.order)?, ["망치", "못"]);
    Ok(())
}

#[test]
fn delivered_goods_stay() -> Res<()> {
    let office = Office::new()?;
    office.meanwhile(|tx| tx.set("deal.line", 1, "done", 1))?;
    let mut browser = office.editing()?;
    assert_eq!(
        browser.data("main", "/draft/line_ids/0/fixed").as_bool(),
        Some(true)
    );
    let locked = browser.data("main", "/draft/line_ids/0/readonly");
    assert_eq!(locked.as_arr().unwrap()[0].as_str(), Some("price"));
    browser.arrange(&[1])?;
    assert_eq!(browser.rows(), ["1", "2"]);
    assert_eq!(
        browser.text("/notice"),
        "고칠 수 없는 항목이라 되돌렸습니다: 품목"
    );
    browser.write_cell(0, "price", "1")?;
    assert_eq!(browser.cell(0, "price"), "1000");
    assert_eq!(
        browser.text("/notice"),
        "고칠 수 없는 항목이라 되돌렸습니다: 값"
    );
    // The other line is free.
    browser.write_cell(1, "price", "1")?;
    assert_eq!(
        (browser.cell(1, "price"), browser.text("/notice")),
        ("1".into(), String::new())
    );
    Ok(())
}

#[test]
fn a_table_whose_lines_come_from_elsewhere() -> Res<()> {
    let fixed = Module {
        models: |_| Ok(()),
        screens: |s: &mut Screens| {
            s.change_form("deal.order", |form| {
                form.change_lines("line_ids", |lines| lines.no_add().no_remove())
            });
        },
        admin: mui::no_screens,
    };
    let office = Office::with(&[MODULE, fixed])?;
    let mut browser = office.editing()?;
    let table = browser.component("main", "line_ids").unwrap();
    assert!(!table.bool("canAdd")?);
    assert!(!table.bool("canRemove")?);
    let refused = "고칠 수 없는 항목이라 되돌렸습니다: 품목";
    browser.arrange(&[1])?;
    assert_eq!(browser.text("/notice"), refused);
    browser.add_line("new_a", "item")?;
    assert_eq!(browser.text("/notice"), refused);
    assert_eq!(browser.rows(), ["1", "2"]);
    browser.write_cell(0, "price", "7")?;
    assert_eq!(browser.cell(0, "price"), "7");
    Ok(())
}

#[test]
fn a_table_that_shows_only_for_some_documents() -> Res<()> {
    let only_rush = Module {
        models: |_| Ok(()),
        screens: |s: &mut Screens| {
            s.change_form("deal.order", |form| {
                form.change_lines("line_ids", |lines| lines.when(field("is_rush").eq(true)))
                    .change_totals(|totals| totals.when(field("is_rush").eq(true)))
            });
        },
        admin: mui::no_screens,
    };
    let office = Office::with(&[MODULE, only_rush])?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    assert!(browser.component("main", "line_ids").is_none());
    assert!(browser.component("main", "totals").is_none());
    browser.press_button("edit")?;
    assert_eq!(browser.component_type("line_ids_frame"), "Notice");
    assert_eq!(browser.component_type("totals"), "Notice");

    // Nobody changes what doesn't show.
    let rows = browser.data("main", "/draft/line_ids");
    browser.arrange(&[1])?;
    assert_eq!(
        browser.text("/notice"),
        "고칠 수 없는 항목이라 되돌렸습니다: 품목"
    );
    assert_eq!(browser.data("main", "/draft/line_ids"), rows);

    browser.fill("is_rush", Json::Bool(true))?;
    assert_eq!(browser.component_type("line_ids"), "LineItems");
    assert_eq!(browser.component_type("totals"), "Totals");
    browser.write("reason", "행사")?;
    browser.write_cell(0, "qty", "4")?;
    browser.press_button("save")?;
    assert!(browser.component("main", "line_ids").is_some());
    assert_eq!(browser.text("/amount"), "₩5,000");
    browser.save(env!("CARGO_TARGET_TMPDIR"), "form_table_when")
}

/// Each answer to an input must come at once, also with many lines and in a debug build.
#[test]
fn two_hundred_lines_stay_quick() -> Res<()> {
    let office = Office::new()?;
    office.meanwhile(|tx| {
        let line = |number: i64| {
            let name = format!("부품 {number}");
            Cmd::Create(vals! { "name" => name, "price" => number, "sequence" => number })
        };
        let lines: Vec<Cmd> = (10..208).map(line).collect();
        tx.write("deal.order", &[office.order], vals! { "line_ids" => lines })
    })?;
    let mut browser = office.editing()?;
    assert_eq!(browser.rows().len(), 200);
    let mut slowest = 0;
    let mut timed = |browser: &mut Browser, step: &dyn Fn(&mut Browser) -> Res<()>| {
        let start = now_millis();
        step(browser)?;
        slowest = slowest.max(now_millis().saturating_sub(start));
        Ok::<(), Error>(())
    };
    timed(&mut browser, &|it| it.write_cell(150, "qty", "7"))?;
    timed(&mut browser, &|it| it.write("title", "큰 주문"))?;
    timed(&mut browser, &|it| it.add_line("new_a", "item"))?;
    timed(&mut browser, &|it| it.write_cell(200, "name", "마지막"))?;
    let turned: Vec<usize> = (0..201).rev().collect();
    timed(&mut browser, &|it| it.arrange(&turned))?;
    timed(&mut browser, &|it| it.press_button("save"))?;
    assert_eq!(browser.notice(), "저장했습니다.");
    let names = office.names(office.order)?;
    assert_eq!((names.len(), names[0].as_str()), (201, "마지막"));
    println!("the slowest answer took {slowest} ms");
    assert!(slowest < 2_000, "{slowest} ms");
    Ok(())
}
