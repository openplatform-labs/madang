//! The invented eight weeks.

use crate::hands::{OUT, count, words};
use crate::setup::{MODULES, check, open};
use app_account::entry;
use app_sale::{check as sale_check, line, order};
use app_stock::transfer;
use mbase::{Dec, Res};
use mkernel::*;
use mui::App;
use mui::testing::Browser;

fn demo() -> Res<App> {
    let app = mui::testing::open(&MODULES)?;
    app.run(&Ctx::system(), app_sale::demo::load)?;
    Ok(app)
}

#[test]
fn it_reads_like_eight_weeks_of_work() -> Res<()> {
    let app = demo()?;
    app.run(&Ctx::system(), |tx| {
        check(tx)?;
        let today = tx.today();
        let since = today.add_days(-56)?;
        for id in tx.search(order::MODEL, Domain::All)? {
            let name = tx.text(order::MODEL, id, "name")?;
            let date = tx.date(order::MODEL, id, "date")?.unwrap();
            assert!(
                since <= date && date <= today && date.weekday() <= 5,
                "{name}"
            );
            if let Some(agreed) = tx.date(order::MODEL, id, "confirmed_on")? {
                assert!(date <= agreed && agreed <= today, "{name}");
                assert!(
                    agreed <= tx.date(order::MODEL, id, "valid_until")?.unwrap(),
                    "{name}"
                );
            }
            for out in tx.links(order::MODEL, id, "transfer_ids")? {
                let done = tx.text(transfer::MODEL, out, "state")? == "done";
                let day = tx.date(transfer::MODEL, out, "date")?.unwrap();
                assert!(day >= date && (day <= today || !done), "{name}");
            }
            assert_eq!(sale_check::gap(tx, id)?, Dec::ZERO, "{name}");
        }
        Ok(())
    })
}

#[test]
fn it_has_something_of_everything() -> Res<()> {
    let app = demo()?;
    app.run(&Ctx::system(), |tx| {
        for state in ["draft", "sent", "confirmed", "cancelled"] {
            let some = field("state").eq(state);
            assert!(tx.count(order::MODEL, some)? >= 2, "{state}");
        }
        for (name, states) in [
            ("delivery_state", vec!["waiting", "partial", "full"]),
            ("invoice_state", vec!["waiting", "due", "done"]),
        ] {
            for state in states {
                let some = field(name).eq(state);
                assert!(tx.count(order::MODEL, some)? >= 1, "{name} {state}");
            }
        }
        // Down payments of thirty percent: one is used up, one is open.
        for state in ["used", "open"] {
            assert_eq!(tx.count("sale.deposit", field("state").eq(state))?, 1);
        }
        assert_eq!(
            tx.count(order::MODEL, field("currency_id.name").eq("USD"))?,
            1
        );
        assert_eq!(tx.count(line::MODEL, field("returned").gt(0))?, 3);
        let refund = field("sale_order_ids")
            .is_set()
            .and(field("kind").eq("sale_refund"));
        let refunds = tx.search(entry::MODEL, refund)?;
        assert_eq!(refunds.len(), 3);
        // Each was taken off what the customer still had to pay.
        assert_eq!(tx.sum(entry::MODEL, &refunds, "residual")?, Dec::ZERO);
        // Every delivery belongs to an order.
        let stray = field("kind").eq("out").and(field("sale_id").is_empty());
        let stray = stray.and(field("return_of_id").is_empty());
        assert_eq!(tx.count(transfer::MODEL, stray)?, 0);
        Ok(())
    })
}

/// Bags with a logo: the line has a column for the options, the papers of others don't.
#[test]
fn options_are_said_once_on_every_paper() -> Res<()> {
    let app = demo()?;
    app.run(&Ctx::system(), |tx| {
        let chosen = field("option_ids")
            .is_set()
            .and(field("invoiced").gt(0))
            .and(field("name").is_empty());
        let own = tx.find(line::MODEL, chosen)?.unwrap();
        let id = tx.link(line::MODEL, own, "order_id")?.unwrap();
        let item = tx
            .find(entry::LINE, field("sale_line_id").eq(own))?
            .unwrap();
        assert_eq!(tx.text(entry::LINE, item, "name")?, "인쇄: 1도 로고");
        let out = tx.links(order::MODEL, id, "transfer_ids")?[0];
        let words = tx.text(transfer::MODEL, out, "sale_wording")?;
        assert!(words.contains("(대): 인쇄: 1도 로고"), "{words}");

        let copy = tx.copy(order::MODEL, id, vals! {})?;
        let place = tx.links(order::MODEL, id, "line_ids")?;
        let place = place.iter().position(|id| *id == own).unwrap();
        let again = tx.links(order::MODEL, copy, "line_ids")?[place];
        for name in ["option_ids", "unit_price", "quantity"] {
            let value = tx.get(line::MODEL, own, name)?;
            assert_eq!(tx.get(line::MODEL, again, name)?, value, "{name}");
        }
        Ok(())
    })
}

/// A week around the turn of the year, and the days around a short month.
#[test]
fn it_can_begin_on_any_day() -> Res<()> {
    for days in [3, 4, 5, 6, 7, 8, 9, 10, 66, 67, 97, 188] {
        let mut db = open(days)?;
        db.run(&Ctx::system(), app_sale::demo::load)?;
        db.run(&Ctx::system(), check)?;
        db.audit()?;
    }
    Ok(())
}

#[test]
fn loading_it_twice_changes_nothing() -> Res<()> {
    let app = demo()?;
    let size = |tx: &mut Tx| {
        let mut sizes = Vec::new();
        for model in [order::MODEL, line::MODEL, transfer::MODEL, entry::MODEL] {
            sizes.push(tx.count(model, Domain::All)?);
        }
        Ok(sizes)
    };
    let before = app.run(&Ctx::system(), size)?;
    app.run(&Ctx::system(), app_sale::demo::load)?;
    assert_eq!(before, app.run(&Ctx::system(), size)?);
    Ok(())
}

/// Every address, with whether something must be on it.
const PLACES: [(&str, bool); 27] = [
    ("list/sale.quote", true),
    ("list/sale.quote?view=table", true),
    ("list/sale.quote?view=board", true),
    ("list/sale.quote?view=chart", true),
    ("list/sale.quote?facets=answer&view=table", true),
    ("list/sale.quote?facets=late&view=table", true),
    ("list/sale.quote?facets=cancelled&view=table", true),
    ("list/sale.quote?group=user_id&view=table", true),
    ("list/sale.order", true),
    ("list/sale.order?view=table", true),
    ("list/sale.order?view=board", true),
    ("list/sale.order?view=chart", true),
    ("list/sale.order?facets=due&view=table", true),
    ("list/sale.order?facets=shipping&view=table", true),
    ("list/sale.order?facets=missing&view=table", false),
    ("list/sale.order?facets=deposit&view=table", true),
    ("list/sale.order?facets=month&view=table", true),
    (
        "list/sale.order?group=confirmed_on%3Amonth&view=table",
        true,
    ),
    ("list/sale.order.line?view=table", true),
    ("list/sale.order.line?view=chart", true),
    ("list/sale.order.line?group=category_id&view=table", true),
    ("report/sale.sales", true),
    ("report/sale.sales?by=product_id", true),
    ("report/sale.sales?by=user_id", true),
    ("report/sale.invoicing", true),
    ("report/sale.invoicing?by=user_id", true),
    ("home", false),
];

#[test]
fn everybody_gets_their_screens() -> Res<()> {
    let app = demo()?;
    for login in ["sales", "sales2", "manager"] {
        let user = app.run(&Ctx::system(), |tx| app_base::demo::user(tx, login))?;
        let mut browser = Browser::of(&app, user)?;
        for (place, is_full) in PLACES {
            browser.visit(place)?;
            assert_eq!(words(&browser, "main", "/notice"), "", "{login}: {place}");
            if login == "manager" && is_full {
                let shown = [
                    "/rows",
                    "/groups",
                    "/board",
                    "/chart/points",
                    "/chart/labels",
                    "/chart/categories",
                ];
                let has_some = shown.iter().any(|path| count(&browser, path) > 0);
                assert!(has_some, "{place} is empty");
            }
        }
        browser.save(OUT, &format!("sale_all_{login}"))?;
    }
    Ok(())
}

#[test]
fn every_order_opens() -> Res<()> {
    let app = demo()?;
    let (user, ids) = app.run(&Ctx::system(), |tx| {
        let user = app_base::demo::user(tx, "manager")?;
        Ok((user, tx.search(order::MODEL, Domain::All)?))
    })?;
    let mut browser = Browser::of(&app, user)?;
    for id in ids {
        let place = format!("form/sale.order/{id}");
        browser.visit(&place)?;
        assert_eq!(browser.location(), place);
        assert_eq!(words(&browser, "main", "/notice"), "");
    }
    browser.save(OUT, "sale_forms")
}
