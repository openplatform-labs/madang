//! A directory in which anything may happen from one time to the next, and people here who work on meanwhile.

use crate::ad::{Ad, SALES, USERS, man};
use crate::chance::Chance;
use app_hr::directory::{self, End, PERSON, RUN};
use app_hr::{department, employee};
use mbase::{Clock, DateTime, Res};
use mkernel::*;
use std::collections::{BTreeMap, BTreeSet};

fn open() -> Res<Db> {
    let mut b = Builder::new();
    app_base::register(&mut b)?;
    app_hr::register(&mut b)?;
    let now = DateTime::from_secs(1_798_070_400)?;
    Db::for_tests(b.build()?, Clock::fixed(now))
}

/// A directory with one group for rights, and four people with accounts whom it doesn't know.
fn fill(tx: &mut Tx) -> Res<i64> {
    let vals = vals! { "name" => "AD", "account_group" => USERS, "least" => 3 };
    let directory = tx.create(directory::MODEL, vals)?;
    let vals = vals! {
        "directory_id" => directory, "name" => "Sales", "key" => SALES,
        "group_id" => tx.xid("group/hr.user")?,
    };
    tx.create(directory::RIGHT, vals)?;
    for number in 0..4 {
        let vals = vals! { "name" => format!("손{number}"), "login" => format!("u{number}") };
        let account = tx.create("res.users", vals)?;
        let vals = vals! {
            "name" => format!("손{number}"), "code" => format!("C{number}"), "user_id" => account,
        };
        tx.create(employee::MODEL, vals)?;
    }
    Ok(directory)
}

fn storm(chance: &mut Chance, ad: &mut Ad) {
    for _ in 0..chance.below(6) {
        let key = format!("k{}", chance.below(25));
        if chance.once_in(5) {
            ad.people.remove(&key);
            continue;
        }
        let mut now = ad.people.get(&key).cloned();
        let now = now.get_or_insert_with(|| man(&format!("u{key}"), &key));
        match chance.below(9) {
            0 => now.is_active = !now.is_active,
            1 => now.login = format!("u{}", chance.below(12)),
            2 => {
                let code = format!("C{}", chance.below(12));
                now.fields.insert("code", code);
            }
            3 => {
                let place = ["", "영업부", "물류부", "기획부"][chance.below(4)];
                now.fields.insert("department", place.to_string());
            }
            4 => {
                let boss = format!("k{}", chance.below(25));
                now.fields.insert("manager", boss);
            }
            5 => {
                now.fields
                    .insert("title", format!("직책{}", chance.below(3)));
            }
            6 => {
                now.fields.remove("title");
                now.fields.remove("manager");
            }
            7 => {
                now.fields.insert("manager", String::new());
            }
            _ => {
                now.fields
                    .insert("name", format!("이름{}", chance.below(9)));
            }
        }
        ad.people.insert(key.clone(), now.clone());
        for group in [USERS, SALES] {
            if chance.once_in(3) {
                ad.quit(group, &key);
            } else {
                ad.join(group, &key);
            }
        }
    }
}

/// Something that somebody does here. It may be refused.
fn meddle(chance: &mut Chance, tx: &mut Tx) -> Res<()> {
    let every = Query::new(Domain::All).archived();
    let people = tx.page(employee::MODEL, &every)?;
    let Some(id) = chance.pick(&people) else {
        return Ok(());
    };
    match chance.below(6) {
        0 => tx.set(employee::MODEL, id, "title", "손으로"),
        1 => {
            let departments = tx.page(department::MODEL, &every)?;
            match chance.pick(&departments) {
                Some(place) => {
                    let is_used = tx.flag(department::MODEL, place, "active")?;
                    tx.set(department::MODEL, place, "active", !is_used)
                }
                None => Ok(()),
            }
        }
        2 => match tx.link(employee::MODEL, id, "user_id")? {
            Some(account) => {
                let is_open = tx.flag("res.users", account, "active")?;
                tx.set("res.users", account, "active", !is_open)
            }
            None => Ok(()),
        },
        3 => {
            let items = field("is_open").eq(true).and(field("may_link").eq(true));
            let items = tx.search(directory::ITEM, items)?;
            match chance.pick(&items) {
                Some(item) => tx
                    .run_action(directory::ITEM, "link", &[item], &vals! {})
                    .map(|_| ()),
                None => Ok(()),
            }
        }
        4 => {
            let later = tx.today().add_days(9)?;
            tx.set(employee::MODEL, id, "hired_on", later)
        }
        _ => {
            let today = vals! { "date" => tx.today() };
            let action = ["leave", "cut_link"][chance.below(2)];
            tx.run_action(employee::MODEL, action, &[id], &today)
                .map(|_| ())
        }
    }
}

/// All employees and accounts that no directory knows, as they are stored.
fn strangers(tx: &mut Tx) -> Res<BTreeMap<String, String>> {
    let (mut employees, mut accounts) = (BTreeSet::new(), BTreeSet::new());
    for link in tx.search(PERSON, Domain::All)? {
        employees.extend(tx.link(PERSON, link, "employee_id")?);
        accounts.extend(tx.link(PERSON, link, "employee_id.user_id")?);
    }
    let mut found = BTreeMap::new();
    for line in tx.dump()?.lines() {
        let mut words = line.splitn(3, ' ');
        let (model, id) = (words.next().unwrap(), words.next().unwrap());
        let Ok(number) = id.parse::<i64>() else {
            continue;
        };
        let is_strange = match model {
            "hr.employee" => !employees.contains(&number),
            "res.users" => !accounts.contains(&number),
            _ => false,
        };
        if is_strange {
            found.insert(format!("{model} {id}"), line.to_string());
        }
    }
    Ok(found)
}

/// Sends until there is nothing more to do. Gives false if an administrator could not approve either.
fn settle(db: &mut Db, ad: &Ad, directory: i64) -> Res<bool> {
    let mut was_quiet = false;
    for _ in 0..12 {
        let before = db.run(&Ctx::system(), strangers)?;
        let run = db.run(&Ctx::system(), |tx| ad.post(tx, directory))?;
        let end = db.run(&Ctx::system(), |tx| ad.finish(tx, run))?;
        assert!(!matches!(end, End::Broken(_)), "{end:?}");
        if end == End::Waiting {
            let run = db.run(&Ctx::system(), |tx| {
                let run = tx.find(RUN, field("state").eq("waiting"))?.unwrap();
                let why = tx.text(RUN, run, "reason")?;
                assert!(!why.contains("적용하다가"), "it can't be done: {why}");
                Ok(tx.flag(RUN, run, "may_approve")?.then_some(run))
            })?;
            let admins = db.run(&Ctx::system(), admins)?;
            // Whoever would lose the own account is refused, and somebody else has to do it.
            let may = run.is_some_and(|run| {
                admins.iter().any(|admin| {
                    let done = db.run(&Ctx::admin(*admin), |tx| {
                        tx.run_action(RUN, "approve", &[run], &vals! {})
                    });
                    done.is_ok()
                })
            });
            if !may {
                return Ok(false);
            }
        }
        let after = db.run(&Ctx::system(), strangers)?;
        for (who, line) in &before {
            assert_eq!(after.get(who), Some(line), "a stranger was changed");
        }
        // Whoever is missing is only counted the first time, so once isn't enough.
        let is_quiet = end == End::Same;
        if is_quiet && was_quiet {
            return Ok(true);
        }
        was_quiet = is_quiet;
    }
    panic!("it never comes to rest");
}

/// Everybody whom the directory has is here as the directory says.
fn agree(tx: &mut Tx, ad: &Ad) -> Res<()> {
    let users = &ad.groups[USERS];
    for link in tx.search(PERSON, Domain::All)? {
        let key = tx.text(PERSON, link, "key")?;
        let id = tx.link(PERSON, link, "employee_id")?.unwrap();
        let account = tx.link(employee::MODEL, id, "user_id")?;
        let is_open = tx.flag(employee::MODEL, id, "user_id.active")?;
        let works = tx.text(employee::MODEL, id, "state")? == "working";
        let Some(man) = ad.people.get(&key).filter(|man| man.is_active) else {
            let is_early = tx.date(employee::MODEL, id, "hired_on")? > Some(tx.today());
            assert!(!works || is_early, "{key} is gone but works");
            assert!(account.is_none() || !is_open, "{key} is gone but logs in");
            continue;
        };
        assert!(works, "{key}");
        assert_eq!(tx.text(employee::MODEL, id, "name")?, man.fields["name"]);
        if let Some(title) = man.fields.get("title") {
            assert_eq!(tx.text(employee::MODEL, id, "title")?, *title);
        }
        assert!(
            !is_open || users.contains(&key),
            "{key} has no right to log in"
        );
        if let Some(account) = account {
            let given = tx.links("res.users", account, "directory_group_ids")?;
            let may = ad
                .groups
                .get(SALES)
                .is_some_and(|sales| sales.contains(&key));
            assert!(given.is_empty() || may, "{key} keeps a right");
        }
    }
    Ok(())
}

/// Those who can log in.
fn admins(tx: &mut Tx) -> Res<Vec<i64>> {
    let system = tx.xid("base.system_user")?;
    let mut found = app_base::user::members(tx, "base.system")?;
    found.retain(|id| *id != system);
    Ok(found)
}

/// The first administrator, whom no directory can touch, goes. Two whom it can take over remain.
fn hand_over(tx: &mut Tx) -> Res<()> {
    let first = tx.xid("base.admin")?;
    for login in ["u0", "u1"] {
        let account = tx.find("res.users", field("login").eq(login))?.unwrap();
        app_base::user::add_groups(tx, account, &["base.system"])?;
    }
    tx.set("res.users", first, "active", false)
}

/// Gives how often it came to an end.
fn season(seed: u64) -> Res<usize> {
    let mut chance = Chance::new(seed);
    let mut db = open()?;
    let directory = db.run(&Ctx::system(), fill)?;
    if seed.is_multiple_of(2) {
        db.run(&Ctx::system(), hand_over)?;
    }
    let mut ad = Ad::new();
    ad.groups.insert(SALES.to_string(), BTreeSet::new());
    let mut settled = Vec::new();
    for step in 0..25 {
        storm(&mut chance, &mut ad);
        for _ in 0..chance.below(3) {
            let _ = db.run(&Ctx::system(), |tx| meddle(&mut chance, tx));
        }
        if settle(&mut db, &ad, directory)? {
            settled.push(step);
            db.run(&Ctx::system(), |tx| agree(tx, &ad))?;
        }
        assert!(!db.run(&Ctx::system(), admins)?.is_empty(), "nobody rules");
    }
    db.audit()?;
    Ok(settled.len())
}

#[test]
fn whatever_happens_the_office_follows_and_strangers_stay() -> Res<()> {
    let seasons: Res<Vec<usize>> = (1..=20).map(season).collect();
    let settled: usize = seasons?.iter().sum();
    assert!(settled > 300, "most of them come to an end: {settled}");
    Ok(())
}
