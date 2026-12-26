//! Who may not see something doesn't learn it in a roundabout way either. The same thing happens in two companies, with
//! other amounts and other words. Whoever has no right to them must get the same answers to everything in both.

use crate::crawl::{Crawler, Seen};
use crate::firm::*;
use app_base::demo;
use mbase::{Date, Res};
use mkernel::*;
use mprogram::standard;
use mui::App;
use mui::testing::{Browser, open};
use std::collections::BTreeMap;

/// What differs between the companies.
struct Secret {
    amount: i64,
    word: &'static str,
}

const SECRETS: [Secret; 2] = [
    Secret {
        amount: 7_654_321,
        word: "파랑",
    },
    Secret {
        amount: 3_210_987,
        word: "노랑",
    },
];

/// What somebody does to find something out. The later ones change things.
#[derive(Debug, Clone, Copy)]
enum Way {
    Look,
    Write,
    Press,
}

/// The administrator, who also has every role in the office, at the administration.
const ADMINISTRATION: &str = "administration";

struct Office {
    app: App,
    admin: App,
}

impl Office {
    fn user(&self, login: &str) -> Res<i64> {
        self.app.run(&Ctx::system(), |tx| demo::user(tx, login))
    }

    fn work<T, F: FnOnce(&mut Tx) -> Res<T>>(&self, login: &str, work: F) -> Res<T> {
        self.app.run(&Ctx::user(self.user(login)?), work)
    }

    fn crawl(&self, login: &str, way: Way) -> Res<Seen> {
        let browser = if login == ADMINISTRATION {
            Browser::of(&self.admin, self.user("admin")?)?
        } else {
            Browser::of(&self.app, self.user(login)?)?
        };
        let words = [SECRETS[0].word, "7654321"];
        let mut crawler = Crawler::new(browser, &words);
        let last = |model: &str| -> Res<i64> {
            self.app.run(&Ctx::system(), |tx| {
                let all = tx.page(model, &Query::new(Domain::All).archived())?;
                Ok(all.into_iter().max().unwrap_or(0))
            })
        };
        match way {
            Way::Look => crawler.look(&last)?,
            Way::Write => crawler.write(&last, 1, 2)?,
            Way::Press => crawler.press(&last)?,
        }
        Ok(crawler.finish())
    }
}

type Story = fn(&Office, &Secret) -> Res<()>;

fn office(secret: &Secret, story: Story) -> Res<Office> {
    let app = open(standard::MODULES)?;
    app.run(&Ctx::system(), standard::load_demo)?;
    let admin = app.admin();
    let office = Office { app, admin };
    story(&office, secret)?;
    Ok(office)
}

/// These people learn nothing of the story when they look at everything, fill in every form and press every button, and
/// `knows` does.
fn nothing_shows(story: Story, knows: &str, strangers: &[&str]) -> Res<()> {
    let offices = [office(&SECRETS[0], story)?, office(&SECRETS[1], story)?];
    let seen = offices[0].crawl(knows, Way::Look)?;
    let is_told = seen.iter().any(|(_, told)| told.contains("7,654,321"));
    assert!(is_told, "the crawler doesn't come near the secret");
    let mut found = Vec::new();
    for way in [Way::Look, Way::Write, Way::Press] {
        for login in strangers {
            compare(&offices, login, way, &mut found)?;
        }
    }
    assert!(found.is_empty(), "{} {found:#?}", found.len());
    Ok(())
}

/// Writes down where this person gets another answer in the second company than in the first.
fn compare(offices: &[Office; 2], login: &str, way: Way, found: &mut Vec<String>) -> Res<()> {
    let one = offices[0].crawl(login, way)?;
    let other = offices[1].crawl(login, way)?;
    let other: BTreeMap<String, String> = other.into_iter().collect();
    for (place, one) in one {
        let Some(other) = other.get(&place) else {
            continue;
        };
        let (one, other) = (without_tokens(&one), without_tokens(other));
        if one != other {
            found.push(format!("{login} {place}: {}", difference(&one, &other)));
        }
    }
    Ok(())
}

/// A new token is random, so it is another one each time and tells nothing.
fn without_tokens(text: &str) -> String {
    let mut parts = text.split("madang_");
    let mut kept = parts.next().unwrap_or("").to_string();
    for part in parts {
        let (directory, rest) = part.split_once('_').unwrap_or((part, ""));
        let rest = rest.trim_start_matches(|c: char| c.is_ascii_hexdigit());
        kept.push_str(&format!("madang_{directory}_{rest}"));
    }
    kept
}

/// Where two texts begin to differ.
fn difference(one: &str, other: &str) -> String {
    let same = one.chars().zip(other.chars());
    let place = same.take_while(|(one, other)| one == other).count();
    let around = |text: &str| -> String {
        let start = place.saturating_sub(60);
        text.chars().skip(start).take(110).collect()
    };
    format!("{} | {}", around(one), around(other))
}

fn line(tx: &mut Tx, code: &str, price: i64) -> Res<Vec<Cmd>> {
    let vals = vals! {
        "product_id" => demo::product(tx, code)?, "quantity" => 1, "unit_price" => price,
    };
    Ok(vec![Cmd::Create(vals)])
}

fn only(found: Vec<i64>) -> i64 {
    assert_eq!(found.len(), 1);
    found[0]
}

/// An order of the second seller, from the quotation to the money.
fn a_sale(office: &Office, secret: &Secret) -> Res<()> {
    let order = office.work("sales2", |tx| {
        let vals = vals! {
            "partner_id" => demo::partner(tx, "DC01")?,
            "customer_ref" => secret.word,
            "note" => secret.word,
            "line_ids" => line(tx, "PAP-A4-80", secret.amount)?,
        };
        let id = tx.create(ORDER, vals)?;
        tx.run_action(ORDER, "confirm", &[id], &vals! { "asked" => true })?;
        tx.post(ORDER, id, secret.word)?;
        Ok(id)
    })?;
    office.work("stock", |tx| {
        let id = only(tx.search(TRANSFER, field("sale_id").eq(order).trusted())?);
        tx.run_action(TRANSFER, "complete", &[id], &vals! {})
    })?;
    office.work("sales2", |tx| {
        tx.run_action(ORDER, "invoice", &[order], &vals! {})
    })?;
    pay(office, field("sale_order_ids").eq(order), secret)
}

fn pay(office: &Office, invoice: Domain, secret: &Secret) -> Res<()> {
    office.work("account", |tx| {
        let id = only(tx.search(ENTRY, invoice)?);
        tx.run_action(ENTRY, "post", &[id], &vals! {})?;
        let args = vals! { "amount" => secret.amount, "rest" => "open", "memo" => secret.word };
        tx.run_action(ENTRY, "pay", &[id], &args)?;
        tx.post(ENTRY, id, secret.word)?;
        Ok(())
    })
}

#[test]
fn the_sale_of_somebody_else() -> Res<()> {
    nothing_shows(
        a_sale,
        "manager",
        &["sales", "stock", "purchase", ADMINISTRATION],
    )
}

fn a_purchase(office: &Office, secret: &Secret) -> Res<()> {
    let order = office.work("purchase", |tx| {
        let vals = vals! {
            "partner_id" => demo::partner(tx, "DV01")?,
            "note" => secret.word,
            "line_ids" => line(tx, "PAP-DIARY", secret.amount)?,
        };
        let id = tx.create(PURCHASE, vals)?;
        tx.run_action(PURCHASE, "confirm", &[id], &vals! {})?;
        Ok(id)
    })?;
    office.work("director", |tx| {
        tx.run_action(PURCHASE, "approve", &[order], &vals! {})
    })?;
    office.work("purchase", |tx| {
        let args = vals! { "ahead" => true, "ref" => "B-1", "date" => tx.today() };
        tx.run_action(PURCHASE, "bill", &[order], &args)
    })?;
    pay(
        office,
        field("line_ids.purchase_line_id.order_id").eq(order),
        secret,
    )
}

#[test]
fn what_is_bought() -> Res<()> {
    nothing_shows(a_purchase, "director", &["sales", "stock"])
}

/// Wages, and money that has come without an invoice.
fn an_entry(office: &Office, secret: &Secret) -> Res<()> {
    office.work("account", |tx| {
        let mut lines = Vec::new();
        for (code, side) in [("6110", "debit"), ("1020", "credit")] {
            let account = tx.xid(&format!("account.account/{code}"))?;
            let vals = vals! {
                "account_id" => account, side => secret.amount, "name" => secret.word,
            };
            lines.push(Cmd::Create(vals));
        }
        let date = Date::from_ymd(2026, 12, 21)?;
        let vals = vals! { "date" => date, "ref" => secret.word, "line_ids" => lines };
        let id = tx.create(ENTRY, vals)?;
        tx.run_action(ENTRY, "post", &[id], &vals! {})?;
        let vals = vals! {
            "direction" => "in", "role" => "customer", "partner_id" => demo::partner(tx, "DC01")?,
            "amount" => secret.amount, "memo" => secret.word,
        };
        let id = tx.create(PAYMENT, vals)?;
        tx.run_action(PAYMENT, "post", &[id], &vals! {})
    })?;
    Ok(())
}

#[test]
fn the_books() -> Res<()> {
    let strangers = ["sales", "manager", "stock", "purchase"];
    nothing_shows(an_entry, "director", &strangers)
}

/// What the goods of an order cost, which only the manager may see and set.
fn a_margin(office: &Office, secret: &Secret) -> Res<()> {
    let order = office.work("sales", |tx| {
        let vals = vals! {
            "partner_id" => demo::partner(tx, "DC01")?,
            "line_ids" => line(tx, "SVC-PRT", 10_000_000)?,
        };
        tx.create(ORDER, vals)
    })?;
    office.work("manager", |tx| {
        let id = only(tx.search(SOLD, field("order_id").eq(order))?);
        tx.set(SOLD, id, "unit_cost", secret.amount)
    })?;
    Ok(())
}

#[test]
fn the_profit_of_an_order() -> Res<()> {
    let strangers = ["sales", "sales2", "stock", "purchase", "account"];
    nothing_shows(a_margin, "manager", &strangers)
}

fn a_chance(office: &Office, secret: &Secret) -> Res<()> {
    office.work("sales2", |tx| {
        let vals = vals! {
            "name" => secret.word, "partner_id" => demo::partner(tx, "DC01")?,
            "expected_revenue" => secret.amount, "note" => secret.word,
            "contact_name" => secret.word, "next_action" => secret.word,
            "next_date" => tx.today(), "close_date" => tx.today(),
        };
        let id = tx.create("crm.lead", vals)?;
        tx.post("crm.lead", id, secret.word)?;
        Ok(())
    })
}

#[test]
fn the_chance_of_somebody_else() -> Res<()> {
    nothing_shows(
        a_chance,
        "manager",
        &["sales", "stock", "purchase", "account"],
    )
}

/// The chance of one seller whose quotation another one goes on with. The quotation leads to it, but doesn't name it.
fn a_quotation_handed_over(office: &Office, secret: &Secret) -> Res<()> {
    a_chance(office, secret)?;
    let order = office.work("sales2", |tx| {
        let chance = only(tx.search("crm.lead", field("name").eq(secret.word))?);
        tx.run_action("crm.lead", "quote", &[chance], &vals! {})?;
        let order = only(tx.search(ORDER, field("lead_id").eq(chance))?);
        let lines = line(tx, "PAP-A4-80", 5_000)?;
        tx.set(ORDER, order, "line_ids", lines)?;
        Ok(order)
    })?;
    let heir = office.user("sales")?;
    office.work("manager", |tx| tx.set(ORDER, order, "user_id", heir))
}

#[test]
fn the_chance_behind_a_quotation() -> Res<()> {
    let strangers = ["sales", "stock", "purchase", "account"];
    nothing_shows(a_quotation_handed_over, "manager", &strangers)
}

/// Goods that came at another price. What the people in the warehouse see of them doesn't
/// tell for how much they were bought. Only what is sold for a part more than it costs does, so that list is away.
fn a_receipt(office: &Office, secret: &Secret) -> Res<()> {
    office.app.run(&Ctx::system(), |tx| {
        let list = only(tx.search("product.pricelist", field("rule_ids.base").eq("cost"))?);
        tx.set("product.pricelist", list, "active", false)
    })?;
    let order = office.work("purchase", |tx| {
        let vals = vals! {
            "partner_id" => demo::partner(tx, "DV01")?,
            "line_ids" => line(tx, "PEN-HB", secret.amount)?,
        };
        let id = tx.create(PURCHASE, vals)?;
        tx.run_action(PURCHASE, "confirm", &[id], &vals! {})?;
        Ok(id)
    })?;
    office.work("director", |tx| {
        tx.run_action(PURCHASE, "approve", &[order], &vals! {})
    })?;
    office.work("stock", |tx| {
        let id = only(tx.search(TRANSFER, field("purchase_id").eq(order).trusted())?);
        tx.run_action(TRANSFER, "complete", &[id], &vals! {})
    })?;
    Ok(())
}

#[test]
fn the_price_of_what_came() -> Res<()> {
    nothing_shows(a_receipt, "director", &["stock"])
}

fn a_quotation(office: &Office, secret: &Secret) -> Res<()> {
    office.work("sales2", |tx| {
        let vals = vals! {
            "partner_id" => demo::partner(tx, "DC01")?,
            "line_ids" => line(tx, "PAP-A4-80", secret.amount)?,
        };
        tx.create(ORDER, vals)?;
        let vals = vals! {
            "name" => secret.word, "partner_id" => demo::partner(tx, "DC01")?,
            "expected_revenue" => secret.amount, "next_date" => tx.today(),
            "next_action" => secret.word,
        };
        tx.create("crm.lead", vals)
    })?;
    Ok(())
}

/// No count and no empty place tells that there is something.
#[test]
fn that_there_is_a_quotation() -> Res<()> {
    let offices = [
        office(&SECRETS[0], a_quotation)?,
        office(&SECRETS[1], |_, _| Ok(()))?,
    ];
    let mut found = Vec::new();
    for login in ["sales", "stock", "purchase"] {
        compare(&offices, login, Way::Look, &mut found)?;
    }
    assert!(found.is_empty(), "{} {found:#?}", found.len());
    Ok(())
}

/// All of this happens in the company of the demo. Another one of the same owner has people with every right there is
/// for work, but only for their own company.
fn next_door(office: &Office, secret: &Secret) -> Res<()> {
    office.app.run(&Ctx::system(), |tx| {
        let company = tx.create("res.company", vals! { "name" => "옆집" })?;
        let mut groups = Vec::new();
        for code in [
            "sales.manager",
            "purchase.manager",
            "stock.manager",
            "account.manager",
            "base.product",
        ] {
            groups.extend(tx.find("res.groups", field("code").eq(code))?);
        }
        let vals = vals! {
            "name" => "옆집 사장", "login" => "neighbour", "group_ids" => groups,
            "company_id" => company, "company_ids" => vec![company],
        };
        tx.create("res.users", vals)
    })?;
    a_sale(office, secret)?;
    a_purchase(office, secret)?;
    an_entry(office, secret)?;
    a_chance(office, secret)
}

#[test]
fn what_the_company_next_door_does() -> Res<()> {
    nothing_shows(next_door, "director", &["neighbour"])
}
