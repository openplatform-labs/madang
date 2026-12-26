//! Conditions that a module has set itself, on a field that the user may not see.

use crate::demo::*;
use mbase::{Json, Res};
use mkernel::*;
use mui::*;

/// Costs are for the boss. What waits here costs more than 40, and the list has what costs less than 100.
const CHEAP: Module = Module {
    models: |b: &mut Builder| {
        b.extend("demo.job")
            .action(Action::new("gather", "모으기", gather))
            .done()
    },
    screens: |s: &mut Screens| {
        s.list(
            ListView::new("demo.job", "싼 수리")
                .named("demo.cheap")
                .stage("demo")
                .only(field("cost").lt(100))
                .columns(&["name", "cost"])
                .facet(Facet::new("some", "조금", field("cost").gt(40)))
                .sort("cost, name desc")
                .todo("some")
                .group_by(&["state"])
                .board(BoardView::by("state").moves(Moves::each(&[("open", "start")])))
                .chart(ChartView::bar("state")),
        );
        s.queue(
            Queue::new("cheap", "싼 것", "demo.cheap")
                .facets(&["some"])
                .sort("cost desc, name")
                .amount("cost"),
        );
        s.stat(Stat::count("cheap", "싼 수리", "demo.cheap").facets(&["some"]));
        s.stat(Stat::count("all", "모든 수리", "demo.cheap"));
        let cheap = || Param::record("job", "수리", "demo.job").limit_to(field("cost").lt(100));
        s.dialog(
            DialogView::new("demo.pick", "고르기", "demo.job")
                .param(cheap())
                .run("start", "고르기"),
        );
        s.button("demo.job", "start", Button::new().asks("demo.pick"));
        s.change_list("demo.job", |list| list.bulk("gather"));
    },
    admin: mui::no_screens,
};

fn gather(_: &mut Tx, _: &[i64], _: &Vals) -> Res<Outcome> {
    Ok(Outcome::OpenList {
        model: "demo.job".to_string(),
        domain: field("cost").gt(1000),
        title: "비싼 것".to_string(),
    })
}

#[test]
fn a_list_opens_although_its_condition_is_on_a_hidden_field() -> Res<()> {
    let demo = Demo::with(&[MODULE, CHEAP]);
    demo.run(|tx| JOBS.iter().try_for_each(|job| add(tx, job).map(|_| ())))?;
    let mut browser = demo.clerk();
    let said = browser.visit("list/demo.cheap")?;
    assert_eq!(
        column(&browser, "name"),
        ["없는 것", "J5", "J4", "J3", "J2"]
    );
    let said = format!("{said:?}");
    assert!(!said.contains("cost") && !said.contains("원가"), "{said}");
    assert!(!said.contains("조금"), "{said}");
    // The user must not look at the costs by choosing the condition.
    browser.visit("list/demo.cheap?facets=some")?;
    assert!(is_error_page(&browser));

    browser.visit("list/demo.cheap?group=state")?;
    assert_eq!(number(&browser, "/count"), 5);
    browser.visit("list/demo.cheap?view=chart")?;
    browser.press(
        "main",
        "chart",
        "onSelect",
        &[("category", "draft"), ("series", "")],
    )?;
    assert_eq!(number(&browser, "/count"), 3);

    // A card is moved only if it is on the list.
    browser.visit("list/demo.cheap?view=board")?;
    for (name, state) in [("J3", "open"), ("J1", "draft")] {
        let id = demo.id(name).to_string();
        let to = [
            ("id", id.as_str()),
            ("from", "draft"),
            ("to", "open"),
            ("after", ""),
        ];
        browser.press("main", "board", "onMove", &to)?;
        assert_eq!(browser.has("dialog"), name == "J3");
        if browser.has("dialog") {
            browser.press("dialog", "run_start", "action", &[])?;
        }
        assert_eq!(demo.text(name, "state"), state);
    }
    Ok(())
}

#[test]
fn work_and_figures_may_count_by_a_hidden_field() -> Res<()> {
    let demo = Demo::with(&[MODULE, CHEAP]);
    demo.run(|tx| JOBS.iter().try_for_each(|job| add(tx, job).map(|_| ())))?;
    let browser = demo.clerk();
    let rail = browser.data("shell", "/rail/1/count");
    assert_eq!(rail.as_int(), Some(5));
    assert_eq!(number(&browser, "/queues/cheap/count"), 5);
    let first = browser.data("main", "/queues/cheap/items/0/title");
    assert_eq!(first.as_str(), Some("J2"));
    assert_eq!(text_at(&browser, "/queues/cheap/items/0/amount"), "-");
    assert_eq!(text_at(&browser, "/stats/cheap/value"), "5건");
    // The list can't be shown with a condition that the user may not use, so nothing leads there.
    assert_eq!(text_at(&browser, "/stats/cheap/location"), "-");
    assert_eq!(
        text_at(&browser, "/stats/all/location"),
        "list/demo.cheap?facets="
    );
    let queue = browser.component("main", "queue").unwrap();
    assert!(queue.get("location").is_none());

    let browser = demo.boss();
    assert_eq!(text_at(&browser, "/queues/cheap/items/0/amount"), "50");
    let queue = browser.component("main", "queue").unwrap();
    assert_eq!(queue.str("location")?, "list/demo.cheap?facets=some");
    assert_eq!(
        text_at(&browser, "/stats/cheap/location"),
        "list/demo.cheap?facets=some"
    );
    Ok(())
}

#[test]
fn an_answer_may_be_limited_by_a_hidden_field() -> Res<()> {
    let demo = Demo::with(&[MODULE, CHEAP]);
    demo.run(|tx| JOBS.iter().try_for_each(|job| add(tx, job).map(|_| ())))?;
    let mut browser = demo.clerk();
    browser.visit(&format!("form/demo.job/{}", demo.id("J1")))?;
    browser.press("main", "run_start", "action", &[])?;
    let args = Json::obj(vec![
        ("source", Json::from("dialog:demo.pick/job")),
        ("row", Json::from("")),
        ("query", Json::from("J")),
        ("limit", Json::Int(9)),
    ]);
    let hits = browser.call("recordSearch", args)?;
    let labels: Vec<&str> = hits
        .as_arr()
        .unwrap()
        .iter()
        .map(|hit| hit.str("label").unwrap())
        .collect();
    assert_eq!(labels, ["J5", "J2", "J3", "J4"]);
    let pick = |name: &str| Json::obj(vec![("id", Json::from(demo.id(name).to_string()))]);
    browser.put("dialog", "/answers/job", pick("J1"));
    browser.press("dialog", "run_start", "action", &[])?;
    assert_eq!(
        browser.data("dialog", "/errors/job").as_str(),
        Some("고를 수 없는 항목입니다.")
    );
    browser.put("dialog", "/answers/job", pick("J4"));
    browser.press("dialog", "run_start", "action", &[])?;
    assert!(!browser.has("dialog"));
    Ok(())
}

#[test]
fn an_action_may_open_records_by_a_hidden_field() -> Res<()> {
    let demo = Demo::with(&[MODULE, CHEAP]);
    demo.run(|tx| JOBS.iter().try_for_each(|job| add(tx, job).map(|_| ())))?;
    let mut browser = demo.clerk();
    browser.visit("list/demo.job")?;
    let id = demo.id("J2").to_string();
    browser.put("main", "/list/selection", strings(&[&id]));
    browser.press("main", "gather", "action", &[])?;
    assert_eq!(column(&browser, "name"), ["J1"]);
    assert_eq!(text_at(&browser, "/note"), "비싼 것");
    Ok(())
}
