//! From a figure to its documents and back, and from one period to the next.

use crate::demo::*;
use mbase::{Json, Res};
use mkernel::*;
use mui::testing::Browser;
use mui::*;

/// Sums by month: a row leads to the report of its month, a cell to the jobs in one state.
const MONTHS: Module = Module {
    models: |_| Ok(()),
    screens: |s: &mut Screens| {
        s.report(
            ReportView::new("demo.months", "달마다", months)
                .stage("demo")
                .param(Param::date("since", "부터"))
                .param(Param::check("lost", "취소도"))
                .shortcuts(years),
        );
        s.list(
            ListView::new("demo.part", "쓴 부품")
                .named("demo.used")
                .stage("demo")
                .columns(&["name", "count"])
                .opens("job_id"),
        );
    },
    admin: mui::no_screens,
};

fn months(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let mut which = field("currency_id.name").eq("KRW");
    if let Value::Date(since) = params.value("since") {
        which = which.and(field("date").ge(since));
    }
    let columns = vec![
        ReportColumn::text("달"),
        ReportColumn::money("모두"),
        ReportColumn::money("접수"),
    ];
    let mut report = Report::new(columns);
    for group in tx.group(
        "demo.job",
        which,
        &["date:month", "currency_id"],
        &["total"],
    )? {
        let currency = group.keys[1].as_ref_id().unwrap_or(0);
        let drafts = group.domain.clone().and(field("state").eq("draft"));
        let ids = tx.search("demo.job", drafts.clone())?;
        let cells = vec![
            ReportCell::Text(group.labels[0].clone()),
            ReportCell::Money(group.sums[0], currency),
            ReportCell::Money(tx.sum("demo.job", &ids, "total")?, currency),
        ];
        let list = Outcome::OpenList {
            model: "demo.job".to_string(),
            domain: drafts,
            title: format!("{}에 접수한 수리", group.labels[0]),
        };
        report.row(
            ReportRow::new(cells)
                .leads_to("report/demo.months?since=2026-12-01")
                .cell_opens(2, list),
        );
    }
    Ok(report)
}

fn years(_: &mut Tx, params: &Vals) -> Res<Shortcuts> {
    let year = |label: &str, day: &str| Shortcut::new(label, vec![("since", day.to_string())]);
    Ok(Shortcuts {
        before: Some(year("2025년", "2025-01-01")),
        choices: vec![year("올해", "2026-01-01"), year("12월", "2026-12-01")],
        after: (!params.date("since").is_ok_and(|day| day.year() > 2026))
            .then(|| year("2027년", "2027-01-01")),
    })
}

fn demo() -> Demo {
    Demo::filled(&[MODULE, MONTHS])
}

fn row_of(browser: &Browser, name: &str) -> String {
    let names = column(browser, "c0");
    let place = names.iter().position(|it| it == name).unwrap();
    text_at(browser, &format!("/rows/{place}/id"))
}

fn crumbs(browser: &Browser) -> Vec<(String, String)> {
    let crumbs = browser.data("main", "/crumbs");
    let text = |crumb: &Json, key: &str| crumb.get(key).and_then(Json::as_str).unwrap().to_string();
    let pairs = crumbs.as_arr().unwrap().iter();
    pairs
        .map(|crumb| (text(crumb, "label"), text(crumb, "location")))
        .collect()
}

#[test]
fn amounts_in_one_currency_name_it_once() -> Res<()> {
    let demo = demo();
    let mut browser = demo.clerk();
    browser.visit("report/demo.months")?;
    assert!(
        text_at(&browser, "/note").ends_with("단위:\u{a0}KRW"),
        "{}",
        text_at(&browser, "/note")
    );
    assert_eq!(column(&browser, "c1"), ["400", "7,300", "0"]);
    // With dollars beside them, each says what it is.
    browser.visit("report/demo.sums")?;
    assert!(!text_at(&browser, "/note").contains("단위"));
    assert!(column(&browser, "c1").iter().any(|it| it.starts_with('$')));
    Ok(())
}

#[test]
fn a_cell_opens_its_own_records_and_the_row_the_rest() -> Res<()> {
    let demo = demo();
    let mut browser = demo.clerk();
    browser.visit("report/demo.months?since=2026-10-01")?;
    let row = row_of(&browser, "2026년 12월");
    let press = |browser: &mut Browser, field: &str| {
        browser.press("main", "table", "onOpen", &[("id", &row), ("field", field)])
    };
    press(&mut browser, "c2")?;
    assert_eq!(column(&browser, "name"), ["J1"]);
    let here = "report/demo.months?since=2026-10-01&lost=";
    let back = crumbs(&browser);
    assert_eq!(back, [("달마다".to_string(), here.to_string())]);
    // Who comes back to the jobs later still finds the way to the report.
    let jobs = browser.location();
    let job = text_at(&browser, "/rows/0/id");
    browser.press("main", "table", "onOpen", &[("id", &job)])?;
    browser.visit(&jobs)?;
    assert_eq!(crumbs(&browser), back);
    // Every other cell and the keyboard take the way of the row.
    for field in ["c1", ""] {
        browser.visit(here)?;
        press(&mut browser, field)?;
        assert!(
            browser
                .location()
                .starts_with("report/demo.months?since=2026-12-01")
        );
    }
    Ok(())
}

#[test]
fn a_shortcut_gives_its_answers_and_keeps_the_others() -> Res<()> {
    let demo = demo();
    let mut browser = demo.clerk();
    browser.visit("report/demo.months?lost=true")?;
    assert_eq!(text_at(&browser, "/shortcuts/chosen"), "");
    let choice = text_at(&browser, "/shortcuts/choices/1/value");
    let answer = browser.press("main", "shortcuts", "onSelect", &[("set", &choice)])?;
    assert!(
        answer.iter().all(|it| it.get("createSurface").is_none()),
        "nothing jumps"
    );
    assert_eq!(text_at(&browser, "/answers/since"), "2026-12-01");
    assert_eq!(text_at(&browser, "/shortcuts/chosen"), choice);
    assert_eq!(column(&browser, "c1"), ["7,300"]);
    assert_eq!(
        browser.location(),
        "report/demo.months?since=2026-12-01&lost=true"
    );
    let after = text_at(&browser, "/shortcuts/after/value");
    browser.press("main", "shortcuts", "onSelect", &[("set", &after)])?;
    assert!(browser.data("main", "/rows").as_arr().unwrap().is_empty());
    assert_eq!(text_at(&browser, "/shortcuts/after/value"), "");
    // Only answers that the report asks for are taken.
    let foreign = "since=2026-12-01&lost=true&hack=1";
    browser.press("main", "shortcuts", "onSelect", &[("set", foreign)])?;
    assert!(!browser.location().contains("hack"));
    Ok(())
}

#[test]
fn a_line_opens_the_document_that_it_belongs_to() -> Res<()> {
    let demo = demo();
    let job = demo.run(|tx| {
        let job = tx.search("demo.job", field("name").eq("J2"))?[0];
        let part = vals! { "job_id" => job, "name" => "나사", "count" => 4 };
        tx.create("demo.part", part)?;
        Ok(job)
    })?;
    let mut browser = demo.clerk();
    browser.visit("list/demo.used")?;
    let part = text_at(&browser, "/rows/0/id");
    browser.press("main", "table", "onOpen", &[("id", &part)])?;
    assert!(
        browser
            .location()
            .starts_with(&format!("form/demo.job/{job}?"))
    );
    Ok(())
}
