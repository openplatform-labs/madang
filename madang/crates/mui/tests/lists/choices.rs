//! Facets, words and addresses, also those that no browser of ours would send.

use crate::demo::*;
use mbase::{Json, Res};
use mui::testing::{Browser, open, user};
use mui::{Module, Screens, StageIcon};

#[test]
fn facets_and_words_narrow_a_list_down() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job?facets=state:draft,state:open,late")?;
    // Either state, and late.
    assert_eq!(column(&browser, "name"), ["J2", "J3"]);
    assert_eq!(text_at(&browser, "/totals/total"), "₩200 · $5.50");
    browser.put("main", "/list/words", Json::from("ㄱㄱㄴ j"));
    browser.press("main", "filter", "onQuery", &[])?;
    assert_eq!(column(&browser, "name"), ["J3"]);
    // Everything stands in the address, and it leads back to the same rows.
    let location = browser.location();
    assert!(location.starts_with("list/demo.job?q="), "{location}");
    let mut other = demo.clerk();
    other.visit(&location)?;
    assert_eq!(column(&other, "name"), ["J3"]);
    assert_eq!(text_at(&other, "/list/words"), "ㄱㄱㄴ j");
    browser.save(env!("CARGO_TARGET_TMPDIR"), "list_facets")
}

#[test]
fn a_new_condition_takes_the_selection_away() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job")?;
    browser.put("main", "/list/selection", strings(&["1", "2"]));
    browser.put("main", "/list/facets", strings(&["urgent"]));
    browser.press("main", "filter", "onQuery", &[])?;
    assert_eq!(browser.data("main", "/list/selection"), strings(&[]));
    Ok(())
}

fn screens_that_choose(s: &mut Screens) {
    s.stage("demo", "수리", StageIcon::Sale);
    let mut jobs = jobs().selected(&["state:draft", "dear"]);
    jobs.bulk.clear();
    s.list(jobs);
}

#[test]
fn a_list_may_choose_facets_itself() -> Res<()> {
    let app = open(&[Module {
        models: MODULE.models,
        screens: screens_that_choose,
        admin: mui::no_screens,
    }])?;
    let clerk = user(&app, "clerk", &["demo.clerk"])?;
    let mut browser = Browser::of(&app, clerk)?;
    browser.visit("list/demo.job")?;
    // The clerk doesn't get to know that there is something about costs.
    let chosen = strings(&["state:draft"]);
    assert_eq!(browser.data("main", "/list/facets"), chosen);
    assert_eq!(browser.location(), "list/demo.job");
    browser.put("main", "/list/facets", strings(&[]));
    browser.press("main", "filter", "onQuery", &[])?;
    // To switch them off is a choice too.
    assert_eq!(browser.location(), "list/demo.job?facets=");
    Ok(())
}

#[test]
fn hostile_addresses_lead_to_a_page_that_says_so() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    let long = format!("list/demo.job?facets={}", "a,".repeat(20_000));
    for location in [
        "list/demo.job?facets=gone",
        "list/demo.job?facets=state:gone",
        "list/demo.job?facets=state",
        "list/demo.job?facets=dear",
        "list/demo.job?facets=state:draft%27%20or%201=1",
        "list/demo.job?sort=cost.desc",
        "list/demo.job?sort=partner_id.is_secret.desc",
        "list/demo.job?sort=date%20desc,cost.asc",
        "list/demo.job?sort=password.asc",
        "list/demo.job?group=cost",
        "list/demo.job?group=name",
        "list/demo.job?group=date",
        "list/demo.job?group=date:decade",
        "list/demo.job?offset=-1",
        "list/demo.job?offset=99999999999999999999999",
        "list/demo.job?view=map",
        "list/demo.job?kept=1",
        "list/demo.job?q=%zz",
        "list/demo.gone",
        "list/res.users",
        "list/",
        long.as_str(),
    ] {
        browser.visit(location)?;
        assert_eq!(browser.status, 200, "{location}");
        assert!(is_error_page(&browser), "{location}");
    }
    // The page before is forgotten, not broken.
    browser.visit("list/demo.job")?;
    assert_eq!(column(&browser, "name").len(), 5);
    browser.save(env!("CARGO_TARGET_TMPDIR"), "list_hostile")
}

#[test]
fn markup_and_noise_in_the_words_are_only_words() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    let noise = "%3Cimg%20src=x%20onerror=alert(1)%3E";
    browser.visit(&format!("list/demo.job?q={noise}"))?;
    assert_eq!(number(&browser, "/count"), 0);
    assert_eq!(
        text_at(&browser, "/list/words"),
        "<img src=x onerror=alert(1)>"
    );
    // Text of users is never part of a component, only of the data.
    let filter = browser.component("main", "filter").unwrap().to_string();
    assert!(!filter.contains("onerror"));
    let endless = "ㄱ ".repeat(5_000);
    browser.put("main", "/list/words", Json::from(endless.as_str()));
    browser.press("main", "filter", "onQuery", &[])?;
    assert_eq!(browser.status, 200);
    assert!(browser.location().len() < 1_000);
    Ok(())
}

#[test]
fn the_same_facet_many_times_counts_once() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    let many = vec!["urgent"; 3_000];
    browser.visit("list/demo.job")?;
    browser.put("main", "/list/facets", strings(&many));
    browser.press("main", "filter", "onQuery", &[])?;
    assert_eq!(column(&browser, "name"), ["J2"]);
    assert_eq!(browser.location(), "list/demo.job?facets=urgent");
    Ok(())
}

#[test]
fn an_event_without_a_state_shows_the_list_as_it_opens() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job")?;
    for here in [
        "list/demo.job",
        "list/demo.gone",
        "home",
        "report/demo.sums",
    ] {
        let context = Json::obj(vec![("here", Json::from(here))]);
        browser.act("list.query", context)?;
        assert_eq!(browser.status, 200, "{here}");
    }
    Ok(())
}

#[test]
fn another_way_to_look_keeps_the_choices() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job?facets=late&sort=name.desc")?;
    browser.press("main", "filter", "onView", &[("view", "board")])?;
    let location = browser.location();
    assert_eq!(
        location,
        "list/demo.job?facets=late&sort=name.desc&view=board"
    );
    assert!(browser.component("main", "board").is_some());
    browser.press("main", "filter", "onView", &[("view", "table")])?;
    assert_eq!(
        browser.location(),
        "list/demo.job?facets=late&sort=name.desc"
    );
    assert_eq!(column(&browser, "name"), ["J4", "J3", "J2"]);
    // This list has no chart.
    browser.visit("list/demo.stages?view=chart")?;
    assert_eq!(browser.location(), "list/demo.stages?view=table");
    Ok(())
}
