//! A machine that stops in the middle, and an office with many people.

use crate::ad::{Ad, USERS, man};
use app_hr::directory::{self, End, RUN};
use app_hr::employee;
use mbase::{Clock, DateTime, Res};
use mkernel::*;
use std::path::{Path, PathBuf};

fn open(folder: &Path) -> Res<Db> {
    let mut b = Builder::new();
    app_base::register(&mut b)?;
    app_hr::register(&mut b)?;
    let now = DateTime::from_secs(1_798_070_400)?;
    Db::open(folder, b.build()?, Clock::fixed(now))
}

fn folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("app_hr-{name}"));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// Sends the first one and approves it.
fn start(db: &mut Db, ad: &Ad) -> Res<i64> {
    let directory = db.run(&Ctx::system(), |tx| {
        let vals = vals! { "name" => "AD", "account_group" => USERS };
        tx.create(directory::MODEL, vals)
    })?;
    let run = db.run(&Ctx::system(), |tx| ad.post(tx, directory))?;
    db.run(&Ctx::system(), |tx| ad.finish(tx, run))?;
    db.run(&Ctx::system(), |tx| {
        let run = tx.find(RUN, field("state").eq("waiting"))?.unwrap();
        tx.run_action(RUN, "approve", &[run], &vals! {})
    })?;
    Ok(directory)
}

fn dump(db: &mut Db) -> Res<String> {
    db.run(&Ctx::system(), |tx| tx.dump())
}

/// The office before and after a synchronization in which the disk may fail at a step.
fn stop(fault: Option<Fault>) -> Res<(String, String, bool)> {
    let folder = folder("stop");
    let mut db = open(&folder)?;
    let mut ad = Ad::new();
    for number in 0..8 {
        ad.add_user(man(&format!("u{number}"), &format!("사원{number}")));
    }
    let directory = start(&mut db, &ad)?;
    ad.man("id-u1").is_active = false;
    let title = "과장".to_string();
    ad.man("id-u2").fields.insert("title", title);
    ad.add_user(man("new", "새사람").with("department", "영업부"));
    let run = db.run(&Ctx::system(), |tx| ad.post(tx, directory))?;
    let before = dump(&mut db)?;
    if let Some(fault) = fault {
        db.simulate(fault);
    }
    let is_confirmed = db.run(&Ctx::system(), |tx| ad.finish(tx, run)).is_ok();
    drop(db);
    let mut db = open(&folder)?;
    let after = dump(&mut db)?;
    db.audit()?;
    // The next one does whatever is left.
    let run = db.run(&Ctx::system(), |tx| ad.post(tx, directory))?;
    db.run(&Ctx::system(), |tx| ad.finish(tx, run))?;
    db.run(&Ctx::system(), |tx| {
        assert_eq!(tx.count(employee::MODEL, employee::working())?, 8);
        Ok(())
    })?;
    drop(db);
    let _ = std::fs::remove_dir_all(&folder);
    Ok((before, after, is_confirmed))
}

/// Either all of it is there after the next start, or nothing.
#[test]
fn a_machine_that_stops_leaves_all_or_nothing() -> Res<()> {
    let (_, wanted, is_confirmed) = stop(None)?;
    assert!(is_confirmed);
    let mut seen = [0, 0];
    for step in 0..4 {
        for fault in [Fault::At(step), Fault::From(step)] {
            let (before, after, is_confirmed) = stop(Some(fault))?;
            let is_done = after == wanted;
            assert!(is_done || after == before, "{step}: a half");
            assert!(is_done || !is_confirmed, "{step}: confirmed and lost");
            seen[usize::from(is_done)] += 1;
        }
    }
    assert!(seen[0] > 0 && seen[1] > 0, "{seen:?}");
    Ok(())
}

fn timed<T, F: FnOnce() -> Res<T>>(what: &str, work: F) -> Res<T> {
    let start = mbase::platform::now_millis();
    let result = work();
    let took = mbase::platform::now_millis().saturating_sub(start);
    println!("{what}: {took} ms");
    result
}

/// `cargo test --release -p app_hr five_thousand -- --ignored --nocapture`
#[test]
#[ignore = "measures, checks little"]
fn five_thousand_people() -> Res<()> {
    let folder = folder("many");
    let mut db = open(&folder)?;
    let mut ad = Ad::new();
    for number in 0..5000 {
        let boss = format!("id-u{}", number / 10);
        let man = man(&format!("u{number}"), &format!("사원{number}"))
            .with("code", &format!("C{number}"))
            .with("title", "사원")
            .with("email", &format!("u{number}@mosang.example"))
            .with("department", &format!("부서{}", number / 50))
            .with("manager", &boss);
        if number % 2 == 0 {
            ad.add_user(man);
        } else {
            ad.add(man);
        }
    }
    let directory = timed("first, with the approval", || start(&mut db, &ad))?;
    let mut send = |ad: &Ad, what: &str| {
        let run = timed(&format!("{what}, sending"), || {
            db.run(&Ctx::system(), |tx| ad.post(tx, directory))
        })?;
        timed(&format!("{what}, finishing"), || {
            db.run(&Ctx::system(), |tx| ad.finish(tx, run))
        })
    };
    assert_eq!(send(&ad, "the same")?, End::Same);
    for number in 0..20 {
        ad.man(&format!("id-u{number}"))
            .fields
            .insert("title", "과장".to_string());
    }
    assert_eq!(send(&ad, "twenty changes")?, End::Applied);
    let _ = std::fs::remove_dir_all(&folder);
    Ok(())
}
