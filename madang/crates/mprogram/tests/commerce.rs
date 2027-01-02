//! A company without a shop for customers is what it is without the module for them, and one that gets the module later
//! can show its customers what was there before.

use app_base::{partner, product};
use app_commerce::{channel, desk, member};
use app_sale::order;
use mbase::{Clock, DateTime, Error, Json, Res};
use mkernel::*;
use mprogram::standard;
use mui::Module;
use std::collections::{BTreeMap, BTreeSet};
use std::{env, fs, process};

type Book = BTreeMap<(String, i64, String), String>;

/// The modules of the program, but for `app_commerce`, which nothing stands on.
fn without() -> Res<Vec<Module>> {
    let mut left = Vec::new();
    for module in standard::MODULES {
        left.push(*module);
        let registry = mui::declare_models(&left, |_: &mut Builder| Ok(()))?;
        if registry.field(member::MODEL, "email").is_ok() {
            left.pop();
        }
    }
    assert_eq!(Some(left.len()), standard::MODULES.len().checked_sub(1));
    Ok(left)
}

fn registry(modules: &[Module]) -> Res<Registry> {
    mui::declare_models(modules, |_: &mut Builder| Ok(()))
}

fn clock() -> Res<Clock> {
    Ok(Clock::fixed(DateTime::from_secs(1_798_070_400)?))
}

fn step<T>(db: &mut Db, work: impl FnOnce(&mut Tx) -> Res<T>) -> Res<T> {
    db.run(&Ctx::system(), work)
}

fn one(found: Option<i64>) -> Res<i64> {
    found.ok_or_else(|| Error::Bug("missing".into()))
}

/// Every value of these fields in the invented company.
fn book(mut db: Db, fields: &BTreeMap<String, Vec<String>>) -> Res<Book> {
    step(&mut db, standard::load_demo)?;
    db.audit()?;
    step(&mut db, |tx| {
        let mut book = Book::new();
        for (model, fields) in fields {
            for id in tx.page(model, &Query::new(Domain::All).archived())? {
                for name in fields {
                    let value = tx.get(model, id, name)?;
                    book.insert((model.clone(), id, name.clone()), format!("{value:?}"));
                }
            }
        }
        Ok(book)
    })
}

#[test]
fn nothing_changes_without_a_shop() -> Res<()> {
    let without = registry(&without()?)?;
    let mut fields = BTreeMap::new();
    for model in without.models() {
        // What the program keeps about its own models and who may read them.
        if model.name.starts_with("ir.") {
            continue;
        }
        let own = without.fields(&model.name)?;
        let own = own.iter().map(|field| field.name.clone());
        fields.insert(
            model.name.clone(),
            own.filter(|name| name != "access_ids").collect(),
        );
    }
    let before = book(Db::for_tests(without, clock()?)?, &fields)?;
    assert!(before.len() > 50_000, "{}", before.len());
    let after = book(
        Db::for_tests(registry(standard::MODULES)?, clock()?)?,
        &fields,
    )?;
    let keys: BTreeSet<_> = before.keys().chain(after.keys()).collect();
    let other: Vec<_> = keys
        .into_iter()
        .filter(|key| before.get(*key) != after.get(*key))
        .take(20)
        .collect();
    assert!(other.is_empty(), "{other:?}");
    Ok(())
}

#[test]
fn a_company_that_gets_the_module_later() -> Res<()> {
    let folder = env::temp_dir().join(format!("madang-commerce-{}", process::id()));
    let place = folder.as_path();
    if place.exists() {
        fs::remove_dir_all(place)?;
    }
    fs::create_dir_all(place)?;
    let mut db = Db::open(place, registry(&without()?)?, clock()?)?;
    step(&mut db, standard::load_demo)?;
    drop(db);

    let mut db = Db::open(place, registry(standard::MODULES)?, clock()?)?;
    db.audit()?;
    let (ctx, channel, old) = step(&mut db, |tx| {
        let old = tx.search(order::MODEL, field("state").eq("confirmed"))?;
        let order = one(old.first().copied())?;
        let customer = one(tx.link(order::MODEL, order, "commercial_id")?)?;
        // The people of ours are what they were.
        let people = tx.search("res.users", app_crm::sellers())?;
        assert!(!people.is_empty());
        let goods = tx.search(product::CATEGORY, field("parent_id").is_empty())?;
        let vals = vals! { "name" => "모두", "category_ids" => goods };
        let catalog = tx.create(channel::CATALOG, vals)?;
        let vals = vals! { "name" => "매장", "catalog_ids" => vec![catalog] };
        let own = tx.create(channel::MODEL, vals)?;
        let vals = vals! { "name" => "구매 담당", "type" => "contact", "parent_id" => customer };
        let person = tx.create(partner::MODEL, vals)?;
        let vals = vals! { "partner_id" => person, "channel_ids" => vec![own], "email" => "a@example.com" };
        let id = tx.create(member::MODEL, vals)?;
        member::set_password(tx, id, "hash")?;
        let found = member::entrance(tx, id, own)?;
        let (ctx, _) = found.ok_or_else(|| Error::Bug("closed".into()))?;
        let theirs = field("commercial_id")
            .eq(customer)
            .and(field("confirmed_on").is_set());
        Ok((ctx, own, tx.count(order::MODEL, theirs)?))
    })?;
    let mut ask = |path: &str, body: &str| {
        let body = Json::parse(body)?;
        db.run(&ctx, |tx| desk::answer(tx, channel, path, &body))
    };
    let told = ask("orders", "{}")?;
    let rows = told.arr("rows")?;
    assert!(old > 0 && rows.len() == old, "{old} {told}");
    for row in rows {
        let mark = row.str("mark")?;
        assert_eq!(mark.len(), 32);
        let one = ask("orders/one", &format!(r#"{{"mark":"{mark}"}}"#))?;
        assert!(!one.arr("lines")?.is_empty());
    }
    let goods = ask("products", "{}")?;
    let mark = goods
        .path("/rows/0/mark")
        .and_then(|it| it.as_str())
        .unwrap_or_default();
    let body = format!(r#"{{"lines":[{{"mark":"{mark}","quantity":1}}]}}"#);
    assert_eq!(ask("prices", &body)?.arr("rows")?.len(), 1);
    db.audit()?;
    drop(db);
    // And it is all there after another start.
    let mut db = Db::open(place, registry(standard::MODULES)?, clock()?)?;
    let body = Json::parse("{}")?;
    let again = db.run(&ctx, |tx| desk::answer(tx, channel, "orders", &body))?;
    assert_eq!(again.to_string(), told.to_string());
    drop(db);
    fs::remove_dir_all(place)?;
    Ok(())
}
