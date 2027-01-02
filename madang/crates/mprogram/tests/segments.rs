//! A company without segments is what it is without the module for them, and one that has them gets most of its lines
//! right without anybody choosing.

use app_account::entry::LINE;
use app_segment::{OF, RESULT, first, segment, settings};
use mbase::{Clock, Date, DateTime, Dec, Error, Res};
use mkernel::*;
use mprogram::standard;
use mui::Module;
use std::collections::{BTreeMap, BTreeSet};

const SETTINGS: &str = "account.settings";

type Book = BTreeMap<(String, i64, String), String>;

/// The modules of the program, but for `app_segment`, which nothing stands on.
fn without() -> Res<Vec<Module>> {
    let mut left = Vec::new();
    for module in standard::MODULES {
        left.push(*module);
        let registry = mui::declare_models(&left, |_: &mut Builder| Ok(()))?;
        if registry.field(segment::MODEL, "name").is_ok() {
            left.pop();
        }
    }
    assert_eq!(Some(left.len()), standard::MODULES.len().checked_sub(1));
    Ok(left)
}

fn open(modules: &[Module]) -> Res<Db> {
    let registry = mui::declare_models(modules, |_: &mut Builder| Ok(()))?;
    Db::for_tests(registry, Clock::fixed(DateTime::from_secs(1_798_070_400)?))
}

fn step<T>(db: &mut Db, work: impl FnOnce(&mut Tx) -> Res<T>) -> Res<T> {
    db.run(&Ctx::system(), work)
}

fn one(found: Option<i64>) -> Res<i64> {
    found.ok_or_else(|| Error::Bug("missing".into()))
}

fn since(tx: &mut Tx, date: &str, common: Option<i64>) -> Res<()> {
    let own = one(tx.find(SETTINGS, Domain::All)?)?;
    let vals = vals! { settings::SINCE => Date::parse(date)?, settings::COMMON => common };
    tx.write(SETTINGS, &[own], vals)
}

fn segment(tx: &mut Tx, name: &str) -> Res<i64> {
    let company = tx.xid("base.company")?;
    tx.create(
        segment::MODEL,
        vals! { "name" => name, "company_id" => company },
    )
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
fn nothing_changes_without_segments() -> Res<()> {
    let without = without()?;
    let mut plain = open(&without)?;
    let mut fields = BTreeMap::new();
    step(&mut plain, |tx| {
        for model in tx.registry().models() {
            // What the program keeps about its own models and who may read them.
            if model.name.starts_with("ir.") {
                continue;
            }
            let own = tx.registry().fields(&model.name)?;
            let own = own.iter().map(|field| field.name.clone());
            fields.insert(
                model.name.clone(),
                own.filter(|name| name != "access_ids").collect(),
            );
        }
        Ok(())
    })?;
    let before = book(plain, &fields)?;
    assert!(before.len() > 50_000, "{}", before.len());
    let mut after = book(open(standard::MODULES)?, &fields)?;
    // There is one right more to give, and nobody has it.
    let code = format!("{:?}", Value::from(app_segment::OWNER));
    let own = after
        .iter()
        .find(|((model, _, name), value)| {
            model == "res.groups" && name == "code" && **value == code
        })
        .map(|((_, id, _), _)| *id);
    let own = one(own)?;
    let people = after.get(&("res.groups".to_string(), own, "people".to_string()));
    assert_eq!(people, Some(&format!("{:?}", Value::Refs(Vec::new()))));
    after.retain(|(model, id, _), _| model != "res.groups" || *id != own);
    let keys: BTreeSet<_> = before.keys().chain(after.keys()).collect();
    let other: Vec<_> = keys
        .into_iter()
        .filter(|key| before.get(*key) != after.get(*key))
        .take(20)
        .collect();
    assert!(other.is_empty(), "{other:?}");
    Ok(())
}

/// What a company would set before it begins: the goods, the sales department, and the accounts that mean one thing.
fn begin(tx: &mut Tx) -> Res<()> {
    app_base::demo::load(tx)?;
    app_hr::demo::load(tx)?;
    let office = segment(tx, "사무용품사업부")?;
    let pack = segment(tx, "포장사업부")?;
    let works = segment(tx, "제작사업부")?;
    let common = segment(tx, "공통")?;
    since(tx, "2026-01-01", Some(common))?;
    let mut rows = Vec::new();
    for (name, own) in [("사무용품", office), ("사무기기", office), ("포장재", pack)] {
        let found = tx.find("product.category", field("name").eq(name))?;
        rows.push(("category", one(found)?, own));
    }
    let sales = tx.find("hr.department", field("name").eq("영업부"))?;
    rows.push(("department", one(sales)?, office));
    for (code, own) in [
        ("6010", common),
        ("6030", common),
        ("6060", common),
        ("6100", common),
        ("6160", common),
        ("4030", works),
        ("6180", works),
    ] {
        rows.push(("account", tx.xid(&format!("account.account/{code}"))?, own));
    }
    for (by, what, own) in rows {
        let name = format!("{by}_id");
        let company = tx.xid("base.company")?;
        let vals = vals! { "by" => by, "company_id" => company, OF => own };
        tx.create(first::MODEL, vals.set(&name, what))?;
    }
    Ok(())
}

#[test]
fn most_lines_get_theirs_by_themselves() -> Res<()> {
    let mut db = open(standard::MODULES)?;
    step(&mut db, begin)?;
    step(&mut db, standard::load_demo)?;
    db.audit()?;
    step(&mut db, |tx| {
        let counted = field("state")
            .eq("posted")
            .and(field("account_type").is_in(RESULT));
        let lines = tx.count(LINE, counted.clone())?;
        let given = tx.count(LINE, counted.clone().and(field(OF).is_set()))?;
        assert!(lines > 200, "{lines}");
        assert!(given * 100 >= lines * 90, "{given} of {lines}");
        // Each line of the result is in one of the sums, and no other line has a segment.
        let mut sum = Dec::ZERO;
        for group in tx.group(LINE, counted.clone(), &[OF], &["balance"])? {
            sum = sum.add(group.sums[0])?;
        }
        let all = tx.search(LINE, counted)?;
        assert_eq!(sum, tx.sum(LINE, &all, "balance")?);
        Ok(())
    })
}
