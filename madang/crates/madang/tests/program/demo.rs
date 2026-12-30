//! The invented company with all modules: stock, books and orders tell the same story, and everybody finds work.

use app_account::entry::LINE;
use app_purchase::line as bought;
use app_stock::{transfer, value};
use mbase::{Clock, DateTime, Dec, Res};
use mkernel::*;
use mprogram::standard;
use mui::testing::{Browser, open};
use mui::{Report, ReportCell, Views, declare};

const BOUGHT: &str = "purchase.order";

/// 2026-12-24 09:00 in Korea.
const NOW: i64 = 1_798_070_400;
const DAY: i64 = 24 * 60 * 60;

/// So many days after the day of the other tests.
fn company(days: i64) -> Res<(Db, Views)> {
    let (registry, views) = declare(standard::MODULES)?;
    let now = NOW.saturating_add(days.saturating_mul(DAY));
    let mut db = Db::for_tests(registry, Clock::fixed(DateTime::from_secs(now)?))?;
    db.run(&Ctx::system(), standard::load_demo)?;
    Ok((db, views.office))
}

fn balance(tx: &mut Tx, code: &str) -> Res<Dec> {
    let own = field("state")
        .eq("posted")
        .and(field("account_id.code").eq(code));
    let lines = tx.search(LINE, own)?;
    tx.sum(LINE, &lines, "balance")
}

/// The sum of a column of the report, in its line at the bottom.
fn total(tx: &mut Tx, views: &Views, key: &str, params: Vals, column: usize) -> Res<Dec> {
    let report: Report = (views.report(key)?.run)(tx, &params)?;
    Ok(match report.totals.get(column) {
        Some(ReportCell::Money(amount, _) | ReportCell::Number(amount)) => *amount,
        _ => Dec::ZERO,
    })
}

fn agrees(tx: &mut Tx, views: &Views) -> Res<()> {
    app_stock::check::invariants(tx)?;
    app_sale::check::invariants(tx)?;
    let today = tx.today();

    let trial = |tx: &mut Tx, column| {
        total(
            tx,
            views,
            "account.trial",
            vals! { "until" => today },
            column,
        )
    };
    assert_eq!(trial(tx, 2)?, trial(tx, 3)?, "debit and credit");
    assert!(trial(tx, 2)?.is_positive());

    let stock = balance(tx, "1210")?;
    assert_eq!(stock, value::value_at(tx, today)?, "the worth of the stock");

    // What has come and isn't billed yet, at the price of its order.
    let mut unbilled = Dec::ZERO;
    for line in tx.search(bought::MODEL, field("order_id.state").eq("confirmed"))? {
        let owed = tx.dec(bought::MODEL, line, "owed")?;
        if !owed.is_zero() && tx.text(bought::MODEL, line, "basis")? == "received" {
            unbilled = unbilled.add(app_purchase::receipt::unit_cost(tx, line)?.mul(owed)?)?;
        }
    }
    let clearing = balance(tx, "2090")?.neg()?;
    assert_eq!(clearing, unbilled, "the clearing account");
    // Only what came these days waits for its bill.
    let waiting = tx.search(BOUGHT, field("invoice_state").eq("to_bill"))?;
    assert!((1..=3).contains(&waiting.len()), "{waiting:?}");
    let old = field("purchase_id")
        .is_in(waiting)
        .and(field("done_date").lt(today.add_days(-11)?));
    assert_eq!(tx.count(transfer::MODEL, old)?, 0);

    for (kind, sign) in [("receivable", 1i64), ("payable", -1)] {
        let own = field("state")
            .eq("posted")
            .and(field("account_type").eq(kind));
        let lines = tx.search(LINE, own)?;
        let booked = tx.sum(LINE, &lines, "balance")?.mul(Dec::from_int(sign)?)?;
        let key = format!("account.{kind}");
        let aged = total(tx, views, &key, vals! { "on" => today }, 7)?;
        assert_eq!(aged, booked, "{kind}");
        assert!(booked.is_positive(), "{kind}");
    }
    // It can pay what it owes.
    assert!(balance(tx, "1020")? > balance(tx, "2010")?.neg()?);
    let stray = |link: &str, kind: &str| {
        field("kind")
            .eq(kind)
            .and(field(link).is_empty())
            .and(field("return_of_id").is_empty())
    };
    assert_eq!(tx.count(transfer::MODEL, stray("sale_id", "out"))?, 0);
    assert_eq!(tx.count(transfer::MODEL, stray("purchase_id", "in"))?, 0);
    Ok(())
}

#[test]
fn stock_books_and_orders_agree_on_any_day() -> Res<()> {
    // Around the turn of the year and a short month, and in summer.
    for days in [0, 3, 8, 67, 188] {
        let (mut db, views) = company(days)?;
        db.run(&Ctx::system(), |tx| agrees(tx, &views))?;
        db.audit()?;
    }
    Ok(())
}

/// Login, and the lists of work that have something to do for the first day.
const MORNING: &[(&str, &[&str])] = &[
    (
        "sales",
        &["crm.next", "crm.stalled", "sale.waiting", "sale.due"],
    ),
    ("sales2", &["crm.next"]),
    (
        "purchase",
        &["purchase.late", "purchase.bill", "stock.short"],
    ),
    ("stock", &["stock.out", "stock.in", "stock.short"]),
    (
        "account",
        &["account.overdue", "account.to_pay", "account.drafts"],
    ),
    ("director", &["purchase.approve"]),
];

#[test]
fn everybody_finds_work_in_the_morning() -> Res<()> {
    let app = open(standard::MODULES)?;
    app.run(&Ctx::system(), standard::load_demo)?;
    for (login, queues) in MORNING {
        let user = app.run(&Ctx::system(), |tx| app_base::demo::user(tx, login))?;
        let mut browser = Browser::of(&app, user)?;
        browser.visit("home")?;
        browser.save(env!("CARGO_TARGET_TMPDIR"), &format!("home_{login}"))?;
        for queue in *queues {
            let title = format!("/queues/{queue}/items/0/title");
            let title = browser.data("main", &title);
            assert!(title.as_str().is_some(), "{login} has no work in {queue}");
        }
    }
    Ok(())
}

/// Whoever sees the button gets a copy. What must have a name or a code of its own has no such button.
#[test]
fn every_button_that_copies_does_so() -> Res<()> {
    let app = open(standard::MODULES)?;
    app.run(&Ctx::system(), standard::load_demo)?;
    let admin = app.run(&Ctx::system(), |tx| app_base::demo::user(tx, "admin"))?;
    let mut browser = Browser::of(&app, admin)?;
    let (_, views) = declare(standard::MODULES)?;
    let mut copied = Vec::new();
    for list in &views.office.lists {
        browser.visit(&format!("list/{}?facets=&view=table", list.key))?;
        let rows = browser
            .data("main", "/rows")
            .as_arr()
            .unwrap_or(&[])
            .to_vec();
        let ids: Vec<String> = rows
            .iter()
            .take(12)
            .filter_map(|row| Some(row.get("id")?.as_str()?.to_string()))
            .collect();
        for id in ids {
            let place = format!("form/{}/{id}", list.model);
            browser.visit(&place)?;
            if browser.component("main", "run_copy").is_some() {
                browser.press("main", "run_copy", "action", &[])?;
                assert_eq!(browser.notice(), "복사했습니다.", "{place}");
                copied.push(list.model.as_str());
            }
        }
    }
    for model in ["sale.order", "account.payment", "product.product"] {
        assert!(copied.contains(&model), "{model}");
    }
    Ok(())
}
