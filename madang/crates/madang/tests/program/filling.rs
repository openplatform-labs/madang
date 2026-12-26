//! Whoever fills in a form is never told of an error of ours, whatever the inputs offer. In a test the kernel also calls it
//! an error if a form shows something else than it will save.

use crate::crawl::Crawler;
use app_base::demo;
use mbase::Res;
use mkernel::*;
use mprogram::standard;
use mui::testing::{Browser, open};

/// The forms of so many of the latest records of each kind.
const LATEST: i64 = 4;
/// The first of them often looks like the second, and the third has no telephone.
const OFFERS: i64 = 3;

fn fills(login: &str, own: &str) -> Res<()> {
    let app = open(standard::MODULES)?;
    app.run(&Ctx::system(), standard::load_demo)?;
    let user = app.run(&Ctx::system(), |tx| demo::user(tx, login))?;
    let last = |model: &str| -> Res<i64> {
        app.run(&Ctx::system(), |tx| {
            let all = tx.page(model, &Query::new(Domain::All).archived())?;
            Ok(all.into_iter().max().unwrap_or(0))
        })
    };
    let mut crawler = Crawler::new(Browser::of(&app, user)?, &[]);
    crawler.write(&last, LATEST, OFFERS)?;
    let filled = crawler.finish();
    let is_change = |place: &str| place.contains("form.change") && place.contains(own);
    let changes = filled.iter().filter(|(place, _)| is_change(place)).count();
    assert!(changes > 20, "{login} fills in {changes} fields of {own}");
    Ok(())
}

#[test]
fn who_sells() -> Res<()> {
    fills("manager", "sale.order")
}

#[test]
fn who_sells_only_their_own() -> Res<()> {
    fills("sales", "crm.lead")
}

#[test]
fn who_buys() -> Res<()> {
    fills("purchase", "purchase.order")
}

#[test]
fn who_keeps_the_stock() -> Res<()> {
    fills("stock", "stock.transfer")
}

#[test]
fn who_keeps_the_books() -> Res<()> {
    fills("account", "account.move")
}

#[test]
fn who_leads() -> Res<()> {
    fills("director", "sale.order")
}
