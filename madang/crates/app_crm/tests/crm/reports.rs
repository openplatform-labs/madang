//! The figures, with numbers that can be checked by hand.

use crate::hands::{OUT, cells, text};
use crate::setup::{Office, day};
use app_crm::lead::{self, MODEL};
use mbase::{Date, Res};
use mkernel::*;
use mui::testing::Browser;

fn table(browser: &Browser) -> Vec<Vec<String>> {
    let columns = ["c0", "c1", "c2", "c3", "c4"].map(|name| cells(browser, name));
    let rows = columns[0].len();
    (0..rows)
        .map(|row| columns.iter().map(|column| column[row].clone()).collect())
        .collect()
}

fn totals(browser: &Browser) -> Vec<String> {
    let names = ["c0", "c1", "c2", "c3", "c4"];
    let at = |name: &&str| text(browser, "main", &format!("/totals/{name}"));
    names.iter().map(at).collect()
}

/// Closes a chance on a day of the past.
fn close(office: &Office, id: i64, is_won: bool, on: Date) -> Res<()> {
    let reason = office.reason()?;
    office.system(|tx| {
        if is_won {
            lead::win(tx, &[id])?;
        } else {
            lead::lose(tx, &[id], reason, "")?;
        }
        tx.set(MODEL, id, "closed_on", on)
    })
}

#[test]
fn the_forecast_weighs_what_is_open() -> Res<()> {
    let office = Office::new()?;
    let one = office.chance(office.ann, "하나", 1_000_000)?;
    let two = office.chance(office.ben, "둘", 3_000_000)?;
    let won = office.chance(office.ann, "셋", 9_000_000)?;
    let january = day("2027-01-15")?;
    office.system(|tx| {
        // An inquiry has nobody to buy yet.
        let vals = vals! { "name" => "문의", "expected_revenue" => 5000, "user_id" => office.ann };
        tx.create(MODEL, vals)?;
        tx.set(MODEL, one, "close_date", january)?;
        tx.set(MODEL, two, "probability", 50)?;
        lead::win(tx, &[won])
    })?;
    let mut browser = office.browser(office.all)?;
    browser.visit("report/crm.forecast")?;
    assert_eq!(
        table(&browser),
        [
            ["2027년 1월", "1", "1,000,000", "100,000", ""],
            ["정하지 않음", "1", "3,000,000", "1,500,000", ""],
        ]
    );
    assert_eq!(
        totals(&browser),
        ["합계", "2", "4,000,000", "1,600,000", ""]
    );
    browser.save(OUT, "reports_forecast")?;
    // A press on a line shows what is behind it, on the board where the work goes on.
    let row = text(&browser, "main", "/rows/1/id");
    browser.press("main", "table", "onOpen", &[("id", row.as_str())])?;
    assert_eq!(text(&browser, "main", "/note"), "진행 중: 정하지 않음");
    assert_eq!(crate::hands::column(&browser, "접수"), ["둘"]);
    Ok(())
}

#[test]
fn the_share_of_those_that_were_won() -> Res<()> {
    let office = Office::new()?;
    let ends = [
        ("가", 100, true, "2026-12-01"),
        ("나", 200, true, "2026-12-31"),
        ("다", 400, false, "2026-12-15"),
        ("라", 800, false, "2026-11-30"),
        ("마", 1600, true, "2026-09-30"),
    ];
    for (name, amount, is_won, on) in ends {
        let id = office.chance(office.ann, name, amount)?;
        close(&office, id, is_won, day(on)?)?;
    }
    let mut browser = office.browser(office.ann)?;
    browser.visit("report/crm.results?since=2026-11-01&until=2026-12-31")?;
    assert_eq!(
        table(&browser),
        [
            ["2026년 11월", "0", "", "1", "0.0"],
            ["2026년 12월", "2", "300", "1", "66.7"],
        ]
    );
    assert_eq!(totals(&browser), ["합계", "2", "300", "2", "50.0"]);
    // Without days, everything.
    browser.visit("report/crm.results?since=&until=&by=user_id")?;
    assert_eq!(table(&browser), [["ann", "3", "1,900", "2", "60.0"]]);
    browser.visit("report/crm.results?since=2026-12-31&until=2026-12-01")?;
    let screen = browser.data("main", "").to_string();
    assert!(screen.contains("종료일"), "{screen}");
    assert!(table(&browser).is_empty());
    Ok(())
}

#[test]
fn why_chances_were_lost() -> Res<()> {
    let office = Office::new()?;
    let today = day("2026-12-24")?;
    for (name, amount) in [("가", 100), ("나", 300)] {
        let id = office.chance(office.ann, name, amount)?;
        close(&office, id, false, today)?;
    }
    let other = office.chance(office.ann, "다", 50)?;
    office.system(|tx| {
        let budget = tx
            .find("crm.lost_reason", field("name").eq("예산이 없음"))?
            .unwrap();
        lead::lose(tx, &[other], budget, "")
    })?;
    let mut browser = office.browser(office.ann)?;
    browser.visit("report/crm.reasons")?;
    assert_eq!(
        table(&browser),
        [
            ["가격이 맞지 않음", "2", "66.7", "400", ""],
            ["예산이 없음", "1", "33.3", "50", ""],
        ]
    );
    assert_eq!(totals(&browser)[..2], ["합계", "3"]);
    browser.save(OUT, "reports_reasons")
}

#[test]
fn an_empty_office_has_empty_figures() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.browser(office.ann)?;
    assert_eq!(text(&browser, "main", "/stats/crm.won/value"), "");
    for report in ["crm.forecast", "crm.results", "crm.reasons"] {
        browser.visit(&format!("report/{report}"))?;
        assert!(table(&browser).is_empty(), "{report}");
        assert_eq!(text(&browser, "main", "/notice"), "");
    }
    Ok(())
}

#[test]
fn the_figures_on_the_home_screen_are_those_of_the_month() -> Res<()> {
    let office = Office::new()?;
    for (name, amount, on) in [
        ("가", 100, "2026-12-01"),
        ("나", 200, "2026-11-30"),
        ("다", 400, "2026-07-01"),
        ("라", 800, "2026-06-30"),
    ] {
        let id = office.chance(office.ann, name, amount)?;
        close(&office, id, true, day(on)?)?;
    }
    let open = office.chance(office.ann, "마", 1000)?;
    let browser = office.browser(office.ann)?;
    let stat = |path: &str| browser.data("main", &format!("/stats/{path}"));
    assert_eq!(stat("crm.won/value").as_str(), Some("₩100"));
    assert_eq!(
        stat("crm.won/trend").to_string(),
        r#"["400","0","0","0","200","100"]"#
    );
    assert_eq!(stat("crm.expected/value").as_str(), Some("₩100"));
    office.as_user(office.ann, |tx| lead::win(tx, &[open]))?;
    let browser = office.browser(office.ann)?;
    assert_eq!(text(&browser, "main", "/stats/crm.won/value"), "₩1,100");
    Ok(())
}
