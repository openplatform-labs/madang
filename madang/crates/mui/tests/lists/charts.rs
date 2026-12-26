//! Charts, and the records behind their parts.

use crate::demo::*;
use mbase::{Json, Res};
use mkernel::*;
use mui::testing::{Browser, open, user};
use mui::*;

fn labels(data: &Json, what: &str) -> Vec<String> {
    let parts = data.arr(what).unwrap().iter();
    parts
        .map(|it| it.str("label").unwrap().to_string())
        .collect()
}

fn texts(data: &Json, series: usize) -> Vec<String> {
    let texts = data.path(&format!("/series/{series}/texts")).unwrap();
    let texts = texts.as_arr().unwrap().iter();
    texts.map(|it| it.as_str().unwrap().to_string()).collect()
}

#[test]
fn months_have_no_gaps_and_currencies_stay_apart() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job?view=chart&facets=late,today")?;
    let chart = browser.component("main", "chart").unwrap();
    assert_eq!(chart.str("title")?, "합계 · 날짜(월)");
    let data = browser.data("main", "/chart");
    assert_eq!(
        labels(&data, "categories"),
        ["2026-10", "2026-11", "2026-12"]
    );
    assert_eq!(labels(&data, "series"), ["KRW", "USD"]);
    assert_eq!(texts(&data, 0), ["₩400", "₩0", "₩300"]);
    assert_eq!(texts(&data, 1), ["$5.50", "$0.00", "$0.00"]);
    // What has no date stands at the end.
    browser.visit("list/demo.job?view=chart")?;
    let labels = labels(&browser.data("main", "/chart"), "categories");
    assert_eq!(labels.last().unwrap(), "없음");
    browser.save(env!("CARGO_TARGET_TMPDIR"), "chart_months")
}

#[test]
fn a_part_of_a_chart_opens_the_records_behind_it() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job?view=chart&facets=late,today")?;
    let data = browser.data("main", "/chart");
    let id = |path: &str| data.path(path).unwrap().as_str().unwrap().to_string();
    let (october, won) = (id("/categories/0/id"), id("/series/0/id"));
    let adds = [("category", october.as_str()), ("series", won.as_str())];
    browser.press("main", "chart", "onSelect", &adds)?;
    assert_eq!(column(&browser, "name"), ["J4"]);
    assert_eq!(text_at(&browser, "/note"), "날짜: 2026년 10월 · KRW");
    let list = browser.location();
    assert!(
        list.starts_with("list/demo.job?facets=late,today&kept="),
        "{list}"
    );
    // The way back to the chart, as it was.
    let crumb = text_at(&browser, "/crumbs/0/location");
    assert_eq!(crumb, "list/demo.job?facets=late,today&view=chart");
    // Conditions go on working below it, and so does another look.
    browser.put("main", "/list/facets", strings(&[]));
    browser.press("main", "filter", "onQuery", &[])?;
    assert_eq!(column(&browser, "name"), ["J4"]);
    browser.press("main", "filter", "onView", &[("view", "chart")])?;
    let data = browser.data("main", "/chart");
    assert_eq!(labels(&data, "categories"), ["2026-10"]);
    // Without a series it is the whole month.
    browser.visit("list/demo.job?view=chart")?;
    let adds = [("category", october.as_str()), ("series", "")];
    browser.press("main", "chart", "onSelect", &adds)?;
    assert_eq!(column(&browser, "name"), ["J3", "J4"]);
    assert_eq!(text_at(&browser, "/note"), "날짜: 2026년 10월");
    // The number means nothing to another session.
    let mut boss = demo.boss();
    boss.visit(&list)?;
    assert!(is_error_page(&boss));
    browser.save(env!("CARGO_TARGET_TMPDIR"), "chart_part")
}

#[test]
fn unknown_parts_are_refused() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job?view=chart")?;
    for adds in [
        // November is on the axis, but there is nothing in it.
        [("category", "2026-11-01"), ("series", "")],
        [("category", "2026-10-02"), ("series", "")],
        [("category", "' or 1"), ("series", "")],
        [("category", "2026-10-01"), ("series", "gone|1")],
        [("category", ""), ("series", "|")],
    ] {
        browser.press("main", "chart", "onSelect", &adds)?;
        assert_eq!(browser.notice(), "이 부분에는 문서가 없습니다.", "{adds:?}");
    }
    assert_eq!(browser.location(), "list/demo.job?view=chart");
    Ok(())
}

fn many_ways(s: &mut Screens) {
    s.stage("demo", "수리", StageIcon::Sale);
    let named = |key: &str, chart: ChartView| {
        ListView::new("demo.job", key)
            .named(key)
            .columns(&["name"])
            .chart(chart)
            .opens_as(Mode::Chart)
    };
    let by_partner = ChartView::bar("partner_id").series("state").stacked();
    s.list(named("counted", by_partner));
    s.list(named("shares", ChartView::donut("state").sum("total")));
    s.list(named("costs", ChartView::line("moment:week").sum("cost")));
}

fn chart_of(app: &App, who: i64, list: &str) -> Res<Json> {
    let mut browser = Browser::of(app, who)?;
    browser.visit(&format!("list/{list}"))?;
    browser.save(env!("CARGO_TARGET_TMPDIR"), &format!("chart_{list}"))?;
    Ok(browser.data("main", "/chart"))
}

#[test]
fn a_chart_counts_and_splits() -> Res<()> {
    let app = open(&[Module {
        models: MODULE.models,
        screens: many_ways,
        admin: mui::no_screens,
    }])?;
    app.run(&Ctx::system(), |tx| {
        for (name, symbol) in [("KRW", "₩"), ("USD", "$")] {
            tx.create("res.currency", vals! { "name" => name, "symbol" => symbol })?;
        }
        for number in 0..30 {
            let partner = tx.create("demo.partner", vals! { "name" => format!("P{number:02}") })?;
            let won = named(tx, "res.currency", "KRW")?;
            // P00 has one job, P01 two, and so on.
            for count in 0..=number {
                let day = tx.today().add_days(-7 * (number - count))?;
                let vals = vals! {
                    "name" => format!("{number}/{count}"),
                    "partner_id" => partner,
                    "currency_id" => won,
                    "total" => mbase::Dec::from(1),
                    "cost" => mbase::Dec::from(1),
                    "state" => if count == 0 { "open" } else { "draft" },
                    "moment" => mbase::DateTime::start_of(day, tx.zone())?,
                };
                tx.create("demo.job", vals)?;
            }
        }
        Ok(())
    })?;
    let clerk = user(&app, "clerk", &["demo.clerk"])?;
    let boss = user(&app, "boss", &["demo.boss"])?;
    // The options in their own order, though there are more of the second.
    let data = chart_of(&app, clerk, "counted")?;
    assert_eq!(labels(&data, "series"), ["접수", "수리 중"]);
    let partners = labels(&data, "categories");
    assert_eq!((partners.len(), partners[0].as_str()), (20, "P10"));
    assert_eq!(texts(&data, 0)[0], "10건");
    let data = chart_of(&app, clerk, "shares")?;
    assert_eq!(labels(&data, "categories"), ["접수", "수리 중"]);
    assert_eq!(texts(&data, 0), ["₩435", "₩30"]);
    // Who may not see the costs gets the table.
    let mut browser = Browser::of(&app, clerk)?;
    browser.visit("list/costs")?;
    assert!(browser.component("main", "chart").is_none());
    assert_eq!(number(&browser, "/count"), 465);
    let data = chart_of(&app, boss, "costs")?;
    let weeks = labels(&data, "categories");
    assert_eq!((weeks.len(), weeks[29].as_str()), (30, "12-21"));
    Ok(())
}
