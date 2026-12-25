//! Amounts that are fine on their own but too large to be added up. One of them must not close the list for everybody.

use crate::demo::*;
use mbase::{Dec, Json, Res};
use mkernel::vals;

const TOO_LARGE: &str = "합계가 너무 큽니다";

fn demo() -> Res<Demo> {
    let demo = Demo::new();
    let most = Dec::parse("900000000000000")?;
    for name in ["J1", "J2"] {
        demo.change(
            name,
            vals! { "total" => most, "date" => demo.run(|tx| Ok(tx.today()))? },
        );
    }
    Ok(demo)
}

#[test]
fn a_list_still_shows_its_rows_and_the_other_sums() -> Res<()> {
    let demo = demo()?;
    let mut browser = demo.clerk();
    browser.visit("list/demo.job")?;
    assert!(!is_error_page(&browser));
    assert_eq!(number(&browser, "/count"), 5);
    assert_eq!(text_at(&browser, "/totals/total"), TOO_LARGE);
    assert_eq!(text_at(&browser, "/totals/hours"), "7.5");
    Ok(())
}

#[test]
fn groups_and_boards_still_count() -> Res<()> {
    let demo = demo()?;
    let mut browser = demo.clerk();
    browser.visit("list/demo.job?group=date:month")?;
    assert!(!is_error_page(&browser));
    let groups = browser.data("main", "/groups");
    let counts: Vec<i64> = groups
        .as_arr()
        .unwrap()
        .iter()
        .map(|group| group.int("count").unwrap())
        .collect();
    assert_eq!(counts.iter().sum::<i64>(), 5);
    assert!(groups.to_string().contains(TOO_LARGE), "{groups}");

    demo.change("J2", vals! { "state" => "draft" });
    browser.visit("list/demo.job?view=board")?;
    let board = browser.data("main", "/board").to_string();
    assert!(board.contains(TOO_LARGE) && board.contains("J1"), "{board}");
    Ok(())
}

#[test]
fn a_chart_says_why_it_is_empty() -> Res<()> {
    let demo = demo()?;
    let mut browser = demo.clerk();
    browser.visit("list/demo.job?view=chart")?;
    assert!(!is_error_page(&browser));
    let note = text_at(&browser, "/note");
    assert!(note.contains(TOO_LARGE), "{note}");
    Ok(())
}

#[test]
fn a_report_keeps_its_inputs() -> Res<()> {
    let demo = demo()?;
    let mut browser = demo.clerk();
    browser.visit("report/demo.sums")?;
    assert!(!is_error_page(&browser));
    assert!(text_at(&browser, "/notice").contains("너무 큽니다"));
    browser.put("main", "/answers/until", Json::from("2026-10-31"));
    browser.press("main", "until", "onChange", &[])?;
    assert_eq!(text_at(&browser, "/notice"), "");
    assert_eq!(column(&browser, "c0").len(), 2);
    Ok(())
}
