//! What a user chooses on a list, and what the server makes of it.

use crate::shop::with_orders;
use mbase::{Error, Res};
use mkernel::*;
use mui::format;
use mui::list::facets::condition;
use mui::testing::Browser;

fn names(tx: &mut Tx, domain: Domain) -> Res<Vec<String>> {
    let ids = tx.search("shop.order", domain)?;
    ids.iter()
        .map(|id| tx.text("shop.order", *id, "name"))
        .collect()
}

fn chosen(facets: &[&str]) -> Res<Vec<String>> {
    let (app, clerk) = with_orders()?;
    let (_, views) = mui::declare(&[crate::shop::MODULE])?;
    let facets: Vec<String> = facets.iter().map(|id| id.to_string()).collect();
    app.run(&Ctx::user(clerk), |tx| {
        let found = condition(tx, views.office.list("shop.order")?, &facets)?;
        names(tx, found)
    })
}

#[test]
fn facets_of_a_group_add_up_and_groups_narrow_down() -> Res<()> {
    assert_eq!(chosen(&[])?, ["A1", "A2", "A3"]);
    assert_eq!(chosen(&["state:draft"])?, ["A1", "A3"]);
    assert_eq!(chosen(&["state:draft", "state:open"])?, ["A1", "A2", "A3"]);
    assert_eq!(chosen(&["state:draft", "late"])?, ["A1"]);
    assert_eq!(chosen(&["late", "today", "state:draft"])?, ["A1", "A3"]);
    assert_eq!(chosen(&["urgent", "state:draft"])?, Vec::<String>::new());
    Ok(())
}

#[test]
fn a_facet_that_nobody_has_declared_is_refused() {
    for id in ["state:gone", "customer", "state"] {
        assert!(matches!(chosen(&[id]), Err(Error::Invalid(_))), "{id}");
    }
}

#[test]
fn currencies_are_never_added_up() -> Res<()> {
    let (app, clerk) = with_orders()?;
    app.run(&Ctx::user(clerk), |tx| {
        let sums = format::sums(tx, "shop.order", &Domain::All, "total")?;
        assert_eq!(
            format::sums_text(tx, "shop.order", "total", &sums)?,
            "₩600 · $5.50"
        );
        // Without the right to a field there is nothing to see, and no error.
        assert!(format::sums(tx, "shop.order", &Domain::All, "cost")?.is_empty());
        let first = tx.find("shop.order", field("name").eq("A1"))?.unwrap();
        assert_eq!(format::text(tx, "shop.order", first, "cost")?, "");
        assert_eq!(format::text(tx, "shop.order", first, "state")?, "초안");
        assert_eq!(format::text(tx, "shop.order", first, "date")?, "2026-12-23");
        Ok(())
    })
}

#[test]
fn the_rail_shows_what_the_user_may_see() -> Res<()> {
    let (app, clerk) = with_orders()?;
    let browser = Browser::of(&app, clerk)?;
    let rail = browser.data("shell", "/rail");
    let stages = rail.as_arr().unwrap();
    // The stage without a list isn't there.
    assert_eq!(stages.len(), 2);
    assert_eq!(stages[1].str("label")?, "가게");
    assert_eq!(stages[1].int("count")?, 2);
    assert_eq!(
        stages[1].arr("children")?[0].str("location")?,
        "list/shop.order"
    );

    let guest = mui::testing::user(&app, "guest", &["base.user"])?;
    let browser = Browser::of(&app, guest)?;
    let rail = browser.data("shell", "/rail");
    assert_eq!(rail.as_arr().unwrap().len(), 1);
    Ok(())
}
