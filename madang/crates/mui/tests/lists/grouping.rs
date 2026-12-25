//! Groups with their sums.

use crate::demo::*;
use mbase::{Json, Res};
use mkernel::*;
use mui::testing::Browser;

/// `(label, count, total)` of each group.
fn groups(browser: &Browser) -> Vec<(String, i64, String)> {
    let groups = browser.data("main", "/groups");
    let groups = groups.as_arr().unwrap_or(&[]);
    groups
        .iter()
        .map(|group| {
            let total = group.get("totals").and_then(|totals| totals.get("total"));
            let label = group.str("label").unwrap().to_string();
            (label, group.int("count").unwrap(), shown(total))
        })
        .collect()
}

fn group(label: &str, count: i64, total: &str) -> (String, i64, String) {
    (label.to_string(), count, total.to_string())
}

#[test]
fn a_list_is_grouped_by_relation_choice_and_month() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job?group=partner_id")?;
    // The two jobs of 김가네 are in two currencies.
    let kim = group("김가네", 2, "₩100 · $5.50");
    let mut by_partner = groups(&browser);
    by_partner.sort();
    let mut expected = vec![
        kim,
        group("박가네", 1, "₩200"),
        group("비밀상사", 1, "₩400"),
        group("없음", 1, "₩0"),
    ];
    expected.sort();
    assert_eq!(by_partner, expected);
    assert_eq!(number(&browser, "/count"), 5);
    assert_eq!(text_at(&browser, "/totals/total"), "₩700 · $5.50");
    // Groups have rows only when they are open.
    assert_eq!(browser.data("main", "/groups/0/rows"), Json::Null);
    assert_eq!(browser.data("main", "/rows"), strings(&[]));

    browser.visit("list/demo.job?group=state")?;
    let by_state = [
        group("접수", 3, "₩100 · $5.50"),
        group("수리 중", 1, "₩200"),
        group("완료", 1, "₩400"),
    ];
    assert_eq!(groups(&browser), by_state);

    browser.visit("list/demo.job?group=date:month&facets=late")?;
    let by_month = [
        group("2026년 12월", 1, "₩200"),
        group("2026년 10월", 2, "₩400 · $5.50"),
    ];
    assert_eq!(groups(&browser), by_month);
    // The newest first, unless the user says otherwise.
    browser.put("main", "/list/sort", Json::from("date asc"));
    browser.press("main", "table", "onQuery", &[])?;
    assert_eq!(groups(&browser)[0].0, "2026년 10월");
    browser.visit("list/demo.job?group=moment:day")?;
    assert_eq!(browser.data("main", "/groups").as_arr().unwrap().len(), 4);
    browser.save(env!("CARGO_TARGET_TMPDIR"), "list_groups")
}

#[test]
fn an_open_group_shows_its_rows() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job?group=state&sort=name.desc")?;
    browser.put("main", "/list/open", strings(&["draft", "gone", "open"]));
    browser.press("main", "table", "onQuery", &[])?;
    let names = |place: usize| {
        let rows = browser.data("main", &format!("/groups/{place}/rows"));
        let rows = rows.as_arr().unwrap_or(&[]).to_vec();
        let names = rows.iter().map(|row| shown(row.path("/cells/name")));
        names.collect::<Vec<String>>()
    };
    assert_eq!(names(0), ["J5", "J3", "J1"]);
    assert_eq!(names(1), ["J2"]);
    assert!(names(2).is_empty());
    // What is open is of no use to others, so it isn't in the address.
    assert_eq!(
        browser.location(),
        "list/demo.job?group=state&sort=name.desc"
    );
    // Back to plain rows.
    browser.put("main", "/list/group", Json::from(""));
    browser.press("main", "filter", "onQuery", &[])?;
    assert_eq!(browser.data("main", "/groups"), Json::Null);
    assert_eq!(column(&browser, "name").len(), 5);
    Ok(())
}

#[test]
fn a_large_group_shows_its_first_rows_and_says_so() -> Res<()> {
    let demo = Demo::empty();
    demo.run(|tx| {
        let currency = named(tx, "res.currency", "KRW")?;
        let rows = (0..130).map(|number| {
            vals! { "name" => format!("N{number:03}"), "currency_id" => currency }
        });
        tx.create_many("demo.job", rows.collect()).map(|_| ())
    })?;
    let mut browser = demo.clerk();
    browser.visit("list/demo.job?group=state")?;
    browser.put("main", "/list/open", strings(&["draft"]));
    browser.press("main", "table", "onQuery", &[])?;
    assert_eq!(groups(&browser), [group("접수 (처음 100건)", 130, "₩0")]);
    let rows = browser.data("main", "/groups/0/rows");
    assert_eq!(rows.as_arr().unwrap().len(), 100);
    Ok(())
}

#[test]
fn too_many_groups_are_cut_with_a_note() -> Res<()> {
    let demo = Demo::empty();
    demo.run(|tx| {
        let currency = named(tx, "res.currency", "KRW")?;
        let mut rows = Vec::new();
        for number in 0..250 {
            let name = format!("P{number:03}");
            let partner = tx.create("demo.partner", vals! { "name" => name.as_str() })?;
            rows.push(vals! {
                "name" => name, "partner_id" => partner, "currency_id" => currency,
            });
        }
        tx.create_many("demo.job", rows).map(|_| ())
    })?;
    let mut browser = demo.clerk();
    browser.visit("list/demo.job?group=partner_id")?;
    assert_eq!(browser.data("main", "/groups").as_arr().unwrap().len(), 200);
    assert_eq!(number(&browser, "/count"), 250);
    assert_eq!(
        text_at(&browser, "/note"),
        "묶음이 많아 처음 200개만 보입니다."
    );
    Ok(())
}
