//! Work goes on while a snapshot is written, and the machine may stop at any moment of it.

use crate::crash::{Folder, dump, history};
use crate::shop::{builder, refused};
use mbase::Res;
use mkernel::*;
use std::fs;

fn add_tag(db: &mut Db, name: &str) -> Res<i64> {
    db.run(&Ctx::system(), |tx| {
        tx.create("shop.tag", vals! { "name" => name })
    })
}

/// Which files there are. `None` for one that isn't there.
struct Files<'f> {
    snapshot: &'f [u8],
    wal: &'f [u8],
    next: Option<&'f [u8]>,
    new: Option<&'f [u8]>,
}

fn put(folder: &Folder, files: &Files) {
    folder.put(files.snapshot, files.wal);
    if let Some(next) = files.next {
        fs::write(folder.file("wal.next"), next).unwrap();
    }
    if let Some(new) = files.new {
        fs::write(folder.file("snapshot.new"), new).unwrap();
    }
}

/// Opens the folder, compares, works on through two more starts, and leaves only the files of a quiet folder.
fn opens_to(folder: &Folder, wanted: &str, what: &str) {
    let mut db = folder.open(builder().unwrap()).unwrap();
    assert!(dump(&mut db) == wanted, "{what}");
    db.audit().unwrap();
    add_tag(&mut db, "뒤").unwrap();
    let after = dump(&mut db);
    drop(db);
    let is_left = folder.file("wal.next").exists();
    assert!(
        !is_left,
        "{what}: the first work and a good end leave two logs"
    );
    let mut db = folder.open(builder().unwrap()).unwrap();
    assert!(dump(&mut db) == after, "{what}: after more work");
    db.checkpoint().unwrap();
    add_tag(&mut db, "끝").unwrap();
    let after = dump(&mut db);
    drop(db);
    for name in ["wal.next", "snapshot.new"] {
        assert!(!folder.file(name).exists(), "{what}: {name} is left");
    }
    let mut db = folder.open(builder().unwrap()).unwrap();
    assert!(dump(&mut db) == after, "{what}: after a snapshot");
}

#[test]
fn every_set_of_files_that_a_crash_can_leave() {
    let folder = Folder::new("sets");
    let before = history(&folder).last().unwrap().1.clone();
    let (old, wal) = folder.bytes();
    let mut db = folder.open(builder().unwrap()).unwrap();
    let mut states = Vec::new();
    let mut next = Vec::new();
    db.checkpoint_during(|db| {
        states.push((0, dump(db)));
        for name in ["하나", "둘", "셋"] {
            add_tag(db, name).unwrap();
            states.push((folder.len("wal.next"), dump(db)));
        }
        assert_eq!(fs::read(folder.file("snapshot")).unwrap(), old);
        assert_eq!(fs::read(folder.file("wal")).unwrap(), wal);
        next = fs::read(folder.file("wal.next")).unwrap();
    })
    .unwrap();
    drop(db);
    assert_eq!(states[0].1, before);
    // The new log has become the log.
    let (new, log) = folder.bytes();
    assert!(log == next && new != old);
    assert!(!folder.file("wal.next").exists());

    let half = &new[..new.len() / 2];
    for end in (0..=next.len())
        .filter(|end| end % 41 == 0 || states.iter().any(|(len, _)| len.abs_diff(*end) < 2))
    {
        let (_, wanted) = states.iter().rev().find(|(len, _)| *len <= end).unwrap();
        let next = &next[..end];
        let sets = [
            // The new snapshot is not begun, half written, and complete without its name.
            (&old, &wal, Some(next), None),
            (&old, &wal, Some(next), Some(half)),
            (&old, &wal, Some(next), Some(new.as_slice())),
            // It is in its place, and the new log isn't yet.
            (&new, &wal, Some(next), None),
        ];
        for (place, (snapshot, wal, next, new)) in sets.into_iter().enumerate() {
            let files = Files {
                snapshot,
                wal,
                next,
                new,
            };
            put(&folder, &files);
            opens_to(&folder, wanted, &format!("set {place}, cut at {end}"));
        }
        folder.put(&new, next);
        opens_to(&folder, wanted, &format!("all in place, cut at {end}"));
    }
}

#[test]
fn a_part_of_the_log_that_is_missing_is_noticed() {
    let folder = Folder::new("parts");
    let states = history(&folder);
    let (old, wal) = folder.bytes();
    let mut db = folder.open(builder().unwrap()).unwrap();
    let mut next = Vec::new();
    db.checkpoint_during(|db| {
        add_tag(db, "하나").unwrap();
        add_tag(db, "둘").unwrap();
        next = fs::read(folder.file("wal.next")).unwrap();
    })
    .unwrap();
    drop(db);
    let mut broken = wal.clone();
    broken[states[1].0 + 60] ^= 1;
    for (what, wal, reason) in [
        ("the old log is empty", &[][..], "빠져"),
        ("its end is missing", &wal[..states[2].0], "빠져"),
        ("its last transaction is cut", &wal[..wal.len() - 3], "빠져"),
        ("it is damaged in the middle", &broken, "손상"),
    ] {
        put(
            &folder,
            &Files {
                snapshot: &old,
                wal,
                next: Some(&next),
                new: None,
            },
        );
        let error = refused(folder.open(builder().unwrap()));
        assert!(error.contains(reason), "{what}: {error}");
    }
}

/// Three transactions while a snapshot is written, and one more after it. Gives all records after the last confirmed
/// one, and after the one that failed, if one did.
fn work_during(db: &mut Db) -> (String, Option<String>) {
    let mut confirmed = dump(db);
    let mut failed = None;
    let mut work = |db: &mut Db, names: &[&str]| {
        for name in names {
            if failed.is_some() {
                return;
            }
            let mut wanted = String::new();
            let result = db.run(&Ctx::system(), |tx| {
                tx.create("shop.tag", vals! { "name" => *name })?;
                wanted = tx.dump()?;
                Ok(())
            });
            match result {
                Ok(()) => confirmed = wanted,
                Err(_) => failed = Some(wanted),
            }
        }
    };
    let _ = db.checkpoint_during(|db| work(db, &["하나", "둘", "셋"]));
    work(db, &["넷"]);
    assert_eq!(dump(db), confirmed, "taken back in memory");
    (confirmed, failed)
}

#[test]
fn a_fault_at_any_step_of_a_snapshot_loses_nothing_confirmed() {
    let folder = Folder::new("steps");
    history(&folder);
    let (snapshot, wal) = folder.bytes();
    let mut quiet = 0;
    for step in 0..40 {
        for fault in [Fault::At(step), Fault::From(step)] {
            folder.put(&snapshot, &wal);
            let mut db = folder.open(builder().unwrap()).unwrap();
            db.simulate(fault);
            let (confirmed, failed) = work_during(&mut db);
            quiet += usize::from(failed.is_none());
            drop(db);
            let found = dump(&mut folder.open(builder().unwrap()).unwrap());
            // What was written but not confirmed may be there after the machine stopped, if it is complete.
            assert!(
                found == confirmed || Some(&found) == failed.as_ref(),
                "{fault:?}"
            );
            opens_to(&folder, &found, &format!("{fault:?}"));
        }
    }
    assert!(quiet >= 20, "the snapshot alone failed too: {quiet}");
}

/// A snapshot that failed leaves two logs. The next one works with them, and may fail as well.
#[test]
fn snapshots_that_fail_again_and_again() {
    let folder = Folder::new("repeats");
    history(&folder);
    for step in 0..30 {
        let mut db = folder.open(builder().unwrap()).unwrap();
        for more in 0..3 {
            // Behind the transactions, so that these are safe.
            let result = db.checkpoint_during(|db| {
                add_tag(db, &format!("{step} {more}")).unwrap();
                db.simulate(Fault::At(step));
            });
            db.simulate(Fault::Never);
            add_tag(&mut db, "사이").unwrap();
            assert!(result.is_err() || step > 10, "{step}");
        }
        let state = dump(&mut db);
        drop(db);
        let mut db = folder.open(builder().unwrap()).unwrap();
        assert!(dump(&mut db) == state, "{step}");
        db.audit().unwrap();
        if step % 3 == 0 {
            // The first one keeps the log that was begun before the failure, and the second begins an empty one.
            db.checkpoint().unwrap();
            assert!(!folder.file("wal.next").exists());
            db.checkpoint().unwrap();
            assert_eq!(folder.len("wal"), 0);
        }
    }
}

/// The names of all tags and the start of the long text.
fn state(tx: &mut Tx) -> Res<Vec<String>> {
    let big = tx.setting("big")?.unwrap_or_default();
    let mut all = vec![big.chars().take(9).collect()];
    for id in tx.search("shop.tag", Domain::All)? {
        all.push(tx.text("shop.tag", id, "name")?);
    }
    Ok(all)
}

/// The same with the thread that writes snapshots by itself, whose steps mix with those of the transactions.
#[test]
fn work_goes_on_while_a_snapshot_is_written() {
    let folder = Folder::new("thread");
    let big = "가".repeat(1_500_000);
    let mut stops = 0;
    for round in 0..8 {
        let mut db = folder.open(builder().unwrap()).unwrap();
        let old = fs::read(folder.file("snapshot")).unwrap();
        let mut confirmed = db.run(&Ctx::system(), state).unwrap();
        let mut failed = None;
        // The first round only works, and the others stop somewhere around the snapshot.
        if round > 0 {
            db.simulate(Fault::From(6 + round * 3));
        }
        // After four long texts a snapshot is due.
        for turn in 0..20 {
            let mut wanted = Vec::new();
            let result = db.run(&Ctx::system(), |tx| {
                if turn < 4 {
                    tx.set_setting("big", &format!("{round} {turn} {big}"))?;
                }
                tx.create("shop.tag", vals! { "name" => format!("{round} {turn}") })?;
                wanted = state(tx)?;
                Ok(())
            });
            if result.is_err() {
                failed = Some(wanted);
                stops += 1;
                break;
            }
            confirmed = wanted;
        }
        drop(db);
        if round == 0 {
            assert!(fs::read(folder.file("snapshot")).unwrap() != old);
            assert!(!folder.file("wal.next").exists());
        }
        let mut db = folder.open(builder().unwrap()).unwrap();
        let found = db.run(&Ctx::system(), state).unwrap();
        assert!(
            found == confirmed || Some(&found) == failed.as_ref(),
            "{round}: {found:?} {confirmed:?}"
        );
        db.audit().unwrap();
        db.checkpoint().unwrap();
        db.checkpoint().unwrap();
    }
    assert!(stops >= 5, "{stops}");
}
