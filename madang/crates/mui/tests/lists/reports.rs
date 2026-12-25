//! Reports with their answers.

use crate::demo::*;
use mbase::{Json, Res};
use mkernel::field;
use mui::testing::Browser;

fn rows(browser: &Browser, field: &str) -> Vec<String> {
    column(browser, field)
}

#[test]
fn a_report_shows_rows_totals_and_a_chart() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("report/demo.sums?from=2026-10-01")?;
    let mut lines: Vec<String> = rows(&browser, "c0")
        .iter()
        .zip(rows(&browser, "c1"))
        .map(|(name, amount)| format!("{name} {amount}"))
        .collect();
    lines.sort();
    let expected = [
        "김가네 $5.50",
        "김가네 ₩7,100",
        "박가네 ₩200",
        "비밀상사 ₩400",
    ];
    assert_eq!(lines, expected);
    assert_eq!(text_at(&browser, "/totals/c1"), "₩7,700 · $5.50");
    assert_eq!(
        text_at(&browser, "/note"),
        "취소한 수리도 셉니다. · 2026-12-24 기준"
    );
    // An answer that isn't in the address has its default.
    assert_eq!(text_at(&browser, "/answers/until"), "2026-12-24");
    assert_eq!(browser.location(), "report/demo.sums?from=2026-10-01");
    let chart = browser.data("main", "/chart/series");
    assert_eq!(chart.as_arr().unwrap().len(), 2);
    browser.save(env!("CARGO_TARGET_TMPDIR"), "report_sums")
}

#[test]
fn a_new_answer_changes_the_data_and_new_columns_the_screen() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("report/demo.sums")?;
    browser.put("main", "/answers/until", Json::from("2026-10-31"));
    let answer = browser.press("main", "until", "onChange", &[])?;
    assert!(answer.iter().all(|it| it.get("updateDataModel").is_some()));
    assert_eq!(rows(&browser, "c1").len(), 2);
    assert_eq!(
        browser.location(),
        "report/demo.sums?from=&until=2026-10-31&by_month="
    );
    browser.put("main", "/answers/by_month", Json::Bool(true));
    let answer = browser.press("main", "by_month", "onChange", &[])?;
    assert!(answer.iter().any(|it| it.get("createSurface").is_some()));
    assert_eq!(rows(&browser, "c2"), ["2026년 10월", "2026년 10월"]);
    assert!(browser.component("main", "chart").is_none());
    assert_eq!(browser.data("main", "/answers/by_month"), Json::Bool(true));
    // The address leads to the same answers.
    let location = browser.location();
    let mut other = demo.clerk();
    other.visit(&location)?;
    assert_eq!(rows(&other, "c2").len(), 2);
    browser.save(env!("CARGO_TARGET_TMPDIR"), "report_answers")
}

#[test]
fn wrong_answers_are_said_at_their_input() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("report/demo.sums")?;
    let before = browser.data("main", "/rows");
    browser.put("main", "/answers/from", Json::from("어제"));
    browser.press("main", "from", "onChange", &[])?;
    assert_ne!(text_at(&browser, "/errors/from"), "-");
    assert_eq!(browser.data("main", "/rows"), before);
    // Each fits, but not both together: the function says so.
    browser.put("main", "/answers/from", Json::from("2027-01-01"));
    browser.press("main", "from", "onChange", &[])?;
    assert_eq!(text_at(&browser, "/errors/from"), "-");
    assert_eq!(text_at(&browser, "/notice"), "끝이 처음보다 이릅니다.");
    browser.put("main", "/answers/from", Json::from("2026-12-01"));
    browser.press("main", "from", "onChange", &[])?;
    assert_eq!(text_at(&browser, "/notice"), "");
    // In an address too. The table comes with the first good answer.
    browser.visit("report/demo.sums?from=nonsense&hack=1&from=2026-01-01")?;
    assert_ne!(text_at(&browser, "/errors/from"), "-");
    assert!(browser.component("main", "table").is_none());
    browser.put("main", "/answers/from", Json::from("2026-10-01"));
    browser.press("main", "from", "onChange", &[])?;
    assert!(browser.component("main", "table").is_some());
    assert!(!browser.location().contains("hack"));
    browser.save(env!("CARGO_TARGET_TMPDIR"), "report_wrong")
}

#[test]
fn a_row_opens_what_it_stands_for() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("report/demo.sums?from=2026-10-01")?;
    let place = rows(&browser, "c0").iter().position(|it| it == "박가네");
    let row = text_at(&browser, &format!("/rows/{}/id", place.unwrap()));
    // The rows before it go while somebody reads the report.
    demo.run(|tx| {
        let first = tx.search("demo.job", field("partner_id.name").eq("김가네"))?;
        tx.delete("demo.job", &first)
    })?;
    browser.press("main", "table", "onOpen", &[("id", &row)])?;
    assert_eq!(column(&browser, "name"), ["J2"]);
    assert_eq!(text_at(&browser, "/note"), "박가네의 수리");
    browser.visit("report/demo.sums?from=2026-10-01")?;
    browser.press("main", "table", "onOpen", &[("id", "0-gone")])?;
    assert!(browser.notice().contains("자료가 바뀌어"));
    for row in ["99", "x", ""] {
        browser.visit("report/demo.sums?from=2026-10-01")?;
        browser.press("main", "table", "onOpen", &[("id", row)])?;
        assert_eq!(browser.notice(), "이 줄에서 열 문서가 없습니다.");
    }
    Ok(())
}

#[test]
fn a_long_report_shows_its_start_and_all_of_its_totals() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("report/demo.numbers")?;
    assert_eq!(rows(&browser, "c0").len(), 1_000);
    assert_eq!(text_at(&browser, "/totals/c1"), "720,600");
    let chart = browser.data("main", "/chart/categories");
    assert_eq!(chart.as_arr().unwrap().len(), 60);
    let note = "줄이 많아 처음 1000개만 보입니다. · 차트에는 처음 60개만 보입니다.";
    assert_eq!(text_at(&browser, "/note"), note);
    let table = browser.component("main", "table").unwrap();
    assert!(table.get("onOpen").is_none());
    Ok(())
}

#[test]
fn a_report_for_others_is_not_there() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    for location in ["report/demo.costs", "report/demo.gone"] {
        browser.visit(location)?;
        assert!(is_error_page(&browser), "{location}");
    }
    let here = Json::obj(vec![("here", Json::from("report/demo.costs"))]);
    let answer = browser.act("list.query", here)?;
    assert!(!format!("{answer:?}").contains("원가"));
    let mut boss = demo.boss();
    boss.visit("report/demo.costs")?;
    assert_eq!(rows(&boss, "c0"), ["5,300"]);
    Ok(())
}
