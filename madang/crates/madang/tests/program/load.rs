//! How long the daily work takes in a company with 50,000 invoices and 200,000 movements of goods. The first run makes
//! them, which takes a while; the later ones only measure.
//!
//! `LOAD=/some/folder DAYS=500 cargo test --release -p madang --test program load:: -- --ignored --nocapture`
//! With `PLACES=home,report/account.trial` only these are visited, `TIMES` times each.

use crate::books;
use crate::firm::{BOUGHT, ENTRY, Firm, GOODS, ORDER, PURCHASE, dec};
use app_base::demo;
use app_sale::{billing, order};
use app_stock::complete;
use mbase::platform::now_millis;
use mbase::{Clock, DateTime, Json, Res};
use mkernel::*;
use mprogram::standard;
use mui::testing::Browser;
use mui::{App, Rules, declare};
use std::path::PathBuf;

const SOLD_A_DAY: usize = 100;
const LINES: usize = 3;

fn folder() -> PathBuf {
    match std::env::var("LOAD") {
        Ok(folder) => PathBuf::from(folder),
        Err(_) => std::env::temp_dir().join("madang-load"),
    }
}

fn number(name: &str, usual: usize) -> usize {
    let given = std::env::var(name).ok();
    given.and_then(|text| text.parse().ok()).unwrap_or(usual)
}

fn nth(ids: &[i64], place: usize) -> i64 {
    let place = place.checked_rem(ids.len()).unwrap_or(0);
    ids.get(place).copied().unwrap_or(0)
}

struct Names {
    customers: Vec<i64>,
    vendors: Vec<i64>,
    goods: Vec<i64>,
    sellers: Vec<i64>,
}

fn names(tx: &mut Tx) -> Res<Names> {
    let mut partners = Vec::new();
    for place in 0..1200 {
        partners.push(vals! { "name" => format!("거래처 {place}"), "type" => "company" });
    }
    let partners = tx.create_many("res.partner", partners)?;
    let (vendors, customers) = partners.split_at(200);
    let mut goods = Vec::new();
    for place in 0..800i64 {
        goods.push(vals! {
            "name" => format!("상품 {place}"), "code" => format!("G{place}"), "is_stocked" => true,
            "list_price" => place.wrapping_mul(37).wrapping_add(1000), "cost" => place.wrapping_add(500),
        });
    }
    let mut sellers = Vec::new();
    for login in ["sales", "sales2", "manager"] {
        sellers.push(demo::user(tx, login)?);
    }
    Ok(Names {
        customers: customers.to_vec(),
        vendors: vendors.to_vec(),
        goods: tx.create_many("product.product", goods)?,
        sellers,
    })
}

/// What the goods of so many days need, from a few vendors.
fn buy(tx: &mut Tx, names: &Names, day: usize) -> Res<()> {
    for turn in 0..5usize {
        let start = day.wrapping_mul(50).wrapping_add(turn.wrapping_mul(10));
        let mut lines = Vec::new();
        for place in 0..10usize {
            lines.push(Cmd::Create(vals! {
                "product_id" => nth(&names.goods, start.wrapping_add(place)),
                "quantity" => 100, "unit_price" => 700,
            }));
        }
        let vendor = nth(&names.vendors, start.wrapping_mul(7));
        let vals = vals! { "partner_id" => vendor, "line_ids" => lines };
        let order = tx.create(PURCHASE, vals)?;
        let today = tx.today();
        app_purchase::order::steps::confirm(tx, order, today)?;
        for transfer in tx.links(PURCHASE, order, "transfer_ids")? {
            complete::complete(tx, transfer, today)?;
        }
        tx.run_action(PURCHASE, "bill", &[order], &vals! {})?;
    }
    Ok(())
}

fn sell(tx: &mut Tx, names: &Names, day: usize) -> Res<()> {
    let mut orders = Vec::new();
    for turn in 0..SOLD_A_DAY {
        let start = day.wrapping_mul(331).wrapping_add(turn.wrapping_mul(17));
        let mut lines = Vec::new();
        for place in 0..LINES {
            lines.push(Cmd::Create(vals! {
                "product_id" => nth(&names.goods, start.wrapping_add(place.wrapping_mul(29))),
                "quantity" => place.wrapping_add(1),
            }));
        }
        orders.push(vals! {
            "partner_id" => nth(&names.customers, start), "line_ids" => lines,
            "user_id" => nth(&names.sellers, turn),
        });
    }
    let orders = tx.create_many(ORDER, orders)?;
    let today = tx.today();
    let mut invoices = Vec::new();
    for (place, id) in orders.iter().enumerate() {
        order::confirm(tx, *id)?;
        if place % 50 == 49 {
            continue;
        }
        for transfer in tx.links(ORDER, *id, "transfer_ids")? {
            complete::complete(tx, transfer, today)?;
        }
        let bill = billing::due(tx, *id)?;
        invoices.extend(billing::create(tx, &[bill])?);
    }
    app_account::entry::post(tx, &invoices)?;
    for (place, id) in invoices.iter().enumerate() {
        if place % 5 != 4 {
            tx.run_action(ENTRY, "pay", &[*id], &vals! {})?;
        }
    }
    Ok(())
}

#[test]
#[ignore = "takes minutes and a gigabyte"]
fn a_large_company_is_made() -> Res<()> {
    let folder = folder();
    std::fs::create_dir_all(&folder)?;
    let mut firm = Firm::open_in(&folder, None)?;
    let names = firm.look(names)?;
    // Something of everything, to begin with.
    for day in 0..16 {
        firm.look(|tx| buy(tx, &names, day))?;
    }
    let mut last = now_millis();
    for day in 0..number("DAYS", 500) {
        firm.pass_days(1)?;
        firm.look(|tx| buy(tx, &names, day))?;
        firm.look(|tx| sell(tx, &names, day))?;
        if day % 25 == 24 {
            let now = now_millis();
            println!("{day}: {} ms for 25 days", now.saturating_sub(last));
            last = now;
        }
    }
    firm.db.checkpoint()?;
    firm.look(|tx| {
        for model in [
            ORDER,
            PURCHASE,
            BOUGHT,
            ENTRY,
            "account.move.line",
            GOODS,
            "mail.log",
        ] {
            println!("{model}: {}", tx.count(model, Domain::All)?);
        }
        Ok(())
    })
}

#[test]
#[ignore = "needs the large company"]
fn the_books_of_a_large_company_are_right() -> Res<()> {
    let (registry, _) = declare(standard::MODULES)?;
    let mut db = Db::open(&folder(), registry, clock()?)?;
    let mut watch = Watch { told: Vec::new() };
    watch.time("invariants", || {
        db.run(&Ctx::system(), |tx| books::hold(tx, false))
    })?;
    watch.time("audit", || db.audit())?;
    println!("{:?}", watch.told);
    Ok(())
}

/// What much of the company leads to. A change of it must not take longer the more there is, or only a little.
const SHARED: [&str; 14] = [
    "res.partner",
    "res.company",
    "res.currency",
    "res.users",
    "uom.uom",
    "product.template",
    "product.product",
    "product.category",
    "account.account",
    "account.journal",
    "account.tax",
    "account.payment.term",
    "stock.location",
    "stock.warehouse",
];

#[test]
#[ignore = "needs the large company"]
fn a_change_of_what_all_share() -> Res<()> {
    let (registry, _) = declare(standard::MODULES)?;
    let mut db = Db::open(&folder(), registry, clock()?)?;
    let mut watch = Watch { told: Vec::new() };
    for model in SHARED {
        let mut changes = Vec::new();
        db.run(&Ctx::system(), |tx| {
            let ids = tx.page(model, &Query::new(Domain::All).order("id").page(0, 40))?;
            let latest = Query::new(Domain::All).order("id desc").page(300, 2);
            let ids = [ids, tx.page(model, &latest)?].concat();
            let fields = tx.registry().fields(model)?;
            for field in fields.iter().filter(|field| field.stored) {
                for id in &ids {
                    let value = tx.get(model, *id, &field.name)?;
                    let other = match (&field.kind, value.clone()) {
                        (Kind::Bool, Value::Bool(value)) => Value::Bool(!value),
                        (Kind::Text, Value::Text(value)) => Value::Text(value + "x"),
                        (Kind::Text, _) => Value::Text("x".to_string()),
                        (Kind::Dec { .. }, Value::Dec(value)) => Value::Dec(value.add(dec("1"))?),
                        (Kind::Choice(all), value) => {
                            let other = all.iter().map(|(key, _)| Value::Text(key.clone()));
                            other.into_iter().find(|key| *key != value).unwrap_or(value)
                        }
                        (Kind::One { to }, value) => {
                            let all = tx.page(to, &Query::new(Domain::All).page(0, 3))?;
                            let mut all = all.into_iter().map(Value::Ref);
                            all.find(|other| *other != value).unwrap_or(value)
                        }
                        _ => continue,
                    };
                    changes.push((*id, field.name.clone(), other, value));
                }
            }
            Ok(())
        })?;
        for (id, field, value, before) in changes {
            watch.time(&format!("{model} {id} {field} {value:?}"), || {
                let done = db.run(&Ctx::system(), |tx| tx.set(model, id, &field, value));
                // Often refused, and that takes as long.
                Ok(done.is_ok())
            })?;
            // The system may do what no person can, and a part of that has no way back.
            let _ = db.run(&Ctx::system(), |tx| tx.set(model, id, &field, before));
        }
    }
    watch.tell();
    Ok(())
}

/// The moment at which the large company was finished.
fn clock() -> Res<Clock> {
    let days = i64::try_from(number("DAYS", 500)).unwrap_or(0);
    let now = days.saturating_mul(86_400).saturating_add(1_798_070_400);
    Ok(Clock::fixed(DateTime::from_secs(now)?))
}

struct Watch {
    told: Vec<(i64, String)>,
}

impl Watch {
    fn time<T, F: FnOnce() -> Res<T>>(&mut self, what: &str, work: F) -> Res<T> {
        let start = now_millis();
        let result = work()?;
        self.told
            .push((now_millis().saturating_sub(start), what.to_string()));
        Ok(result)
    }

    /// The slowest first.
    fn tell(mut self) {
        self.told.sort();
        self.told.reverse();
        println!("{} answers", self.told.len());
        for (millis, what) in self.told.iter().take(number("SHOW", 60)) {
            println!("{millis} ms {what}");
        }
    }
}

#[test]
#[ignore = "needs the large company"]
fn a_day_in_a_large_company() -> Res<()> {
    let mut watch = Watch { told: Vec::new() };
    let (registry, views) = declare(standard::MODULES)?;
    let models: Vec<String> = views.office.forms.keys().cloned().collect();
    let db = watch.time("start", || Db::open(&folder(), registry, clock()?))?;
    let app = App::new(db, views, clock()?, Rules::default());
    let (_, views) = declare(standard::MODULES)?;
    for login in ["director", "account", "sales", "stock"] {
        let user = app.run(&Ctx::system(), |tx| demo::user(tx, login))?;
        let mut browser = Browser::of(&app, user)?;
        let mut visit = |watch: &mut Watch, place: String| {
            watch.time(&format!("{login} {place}"), || browser.visit(&place))
        };
        if let Ok(places) = std::env::var("PLACES") {
            for place in places.split(',') {
                for _ in 0..number("TIMES", 10) {
                    visit(&mut watch, place.to_string())?;
                }
            }
            continue;
        }
        visit(&mut watch, "home".to_string())?;
        for list in &views.office.lists {
            visit(&mut watch, format!("list/{}", list.key))?;
            let base = format!("list/{}?facets=", list.key);
            for mode in list.modes() {
                visit(&mut watch, format!("{base}&view={}", mode.as_str()))?;
            }
            visit(&mut watch, format!("{base}&view=table&q=거래처 77"))?;
            for column in &list.columns {
                visit(
                    &mut watch,
                    format!("{base}&view=table&sort={}.desc", column.path),
                )?;
            }
            for group in &list.group_by {
                visit(&mut watch, format!("{base}&view=table&group={group}"))?;
            }
        }
        for report in &views.office.reports {
            visit(&mut watch, format!("report/{}", report.key))?;
        }
        for model in &models {
            let last = Query::new(Domain::All).order("id desc").page(20, 1);
            let ids = app.run(&Ctx::system(), |tx| tx.page(model, &last))?;
            for id in ids {
                visit(&mut watch, format!("form/{model}/{id}"))?;
            }
            visit(&mut watch, format!("form/{model}/new"))?;
        }
        for (source, query) in [
            ("sale.order/partner_id", "거래처 9"),
            ("sale.order/line_ids/product_id", "상품 7"),
            ("account.payment/document_ids", ""),
            ("stock.move/lot_id", ""),
        ] {
            let args = Json::obj(vec![
                ("source", Json::from(source)),
                ("row", Json::from("")),
                ("query", Json::from(query)),
                ("limit", Json::from(20i64)),
            ]);
            watch.time(&format!("{login} picks {source}"), || {
                Ok(browser.call("recordSearch", args).is_ok())
            })?;
        }
        for word in ["S27", "거래처 77", "미수금"] {
            let args = Json::obj(vec![
                ("query", Json::from(word)),
                ("limit", Json::from(20i64)),
            ]);
            watch.time(&format!("{login} searches {word}"), || {
                Ok(browser.call("commandSearch", args).is_ok())
            })?;
        }
    }
    if std::env::var("PLACES").is_err() {
        steps(&app, &mut watch)?;
    }
    watch.tell();
    Ok(())
}

/// One sale and one purchase from the beginning to the money, each step as a request of its own.
fn steps(app: &App, watch: &mut Watch) -> Res<()> {
    let system = Ctx::system();
    let last = |model: &'static str| {
        app.run(&system, |tx| {
            let last = Query::new(Domain::All).order("id desc").page(0, 1);
            Ok(tx.page(model, &last)?.first().copied().unwrap_or(0))
        })
    };
    let act = |watch: &mut Watch, model: &'static str, action: &str, id: i64, args: Vals| {
        watch.time(&format!("{model} {action}"), || {
            app.run(&system, |tx| tx.run_action(model, action, &[id], &args))
        })
    };
    let (customer, product, seller) = app.run(&system, |tx| {
        let partner = tx.find("res.partner", field("name").eq("거래처 777"))?;
        let product = tx.find("product.product", field("name").eq("상품 77"))?;
        Ok((partner, product, demo::user(tx, "sales")?))
    })?;
    let line = |price: &str| {
        vec![Cmd::Create(vals! {
            "product_id" => product, "quantity" => 2, "unit_price" => dec(price),
        })]
    };
    let sale = vals! { "partner_id" => customer, "user_id" => seller, "line_ids" => line("1000") };
    let sale = watch.time("sale.order create", || {
        app.run(&system, |tx| tx.create(ORDER, sale))
    })?;
    act(watch, ORDER, "confirm", sale, vals! {})?;
    let delivery = last("stock.transfer")?;
    act(watch, "stock.transfer", "complete", delivery, vals! {})?;
    act(watch, ORDER, "invoice", sale, vals! {})?;
    let invoice = last(ENTRY)?;
    act(watch, ENTRY, "post", invoice, vals! {})?;
    act(watch, ENTRY, "pay", invoice, vals! {})?;
    let bought = vals! { "partner_id" => customer, "line_ids" => line("700") };
    let bought = watch.time("purchase.order create", || {
        app.run(&system, |tx| tx.create(PURCHASE, bought))
    })?;
    act(watch, PURCHASE, "confirm", bought, vals! {})?;
    let receipt = last("stock.transfer")?;
    act(watch, "stock.transfer", "complete", receipt, vals! {})?;
    act(watch, PURCHASE, "bill", bought, vals! {})?;
    let bill = last(ENTRY)?;
    app.run(&system, |tx| {
        let today = tx.today();
        tx.set(ENTRY, bill, "invoice_date", today)
    })?;
    act(watch, ENTRY, "post", bill, vals! {})?;
    act(watch, ENTRY, "reverse", bill, vals! { "mode" => "now" })?;
    Ok(())
}

#[test]
#[ignore = "needs the large company, and writes as much again"]
fn nobody_waits_for_a_snapshot() -> Res<()> {
    let (registry, _) = declare(standard::MODULES)?;
    let mut db = Db::open(&folder(), registry, clock()?)?;
    let new = folder().join("snapshot.new");
    let large = "가".repeat(2_000_000);
    let mut count = 0;
    let mut write = |db: &mut Db, text: &str| {
        count += 1;
        let start = now_millis();
        db.run(&Ctx::system(), |tx| {
            tx.set_setting("load", &format!("{count}{text}"))
        })?;
        Ok::<i64, mbase::Error>(now_millis().saturating_sub(start))
    };
    let mut begun = 0;
    while !new.exists() {
        begun = write(&mut db, &large)?;
    }
    let mut waits = Vec::new();
    while new.exists() {
        waits.push(write(&mut db, "")?);
    }
    waits.sort();
    let longest = waits.last().copied().unwrap_or(0);
    println!(
        "{} transactions during a snapshot, the longest {longest} ms, and {begun} ms for 6 MB when it began",
        waits.len()
    );
    assert!(longest.max(begun) < 200);
    Ok(())
}
