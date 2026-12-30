//! What is left after a crash, or after somebody damaged the files.

use crate::shop::{Shop, builder, clock, fill, line, refused};
use mbase::Res;
use mkernel::*;
use mpg::testing::{Base, is_asked};
use std::fs;
use std::path::{Path, PathBuf};

/// A folder for one test, which goes away at its end.
pub struct Folder(PathBuf, Option<Base>);

impl Folder {
    pub fn new(name: &str) -> Folder {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("mkernel-{name}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Folder(path, None)
    }

    /// The same, or an empty database in PostgreSQL if the tests are run for that.
    pub fn either(name: &str) -> Folder {
        let mut folder = Folder::new(name);
        folder.1 = is_asked().then(|| Base::new().unwrap());
        folder
    }

    pub fn open(&self, builder: Builder) -> Res<Db> {
        if let Some(base) = &self.1 {
            return Db::open_in_postgres(base.place.clone(), builder.build()?, clock());
        }
        Db::open(&self.0, builder.build()?, clock())
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    pub fn len(&self, name: &str) -> usize {
        usize::try_from(fs::metadata(self.file(name)).unwrap().len()).unwrap()
    }

    pub fn bytes(&self) -> (Vec<u8>, Vec<u8>) {
        if let Some(base) = &self.1 {
            return (contents(base), Vec::new());
        }
        (
            fs::read(self.file("snapshot")).unwrap(),
            fs::read(self.file("wal")).unwrap(),
        )
    }

    pub fn put(&self, snapshot: &[u8], wal: &[u8]) {
        for name in ["wal.next", "snapshot.new"] {
            let _ = fs::remove_file(self.file(name));
        }
        fs::write(self.file("snapshot"), snapshot).unwrap();
        fs::write(self.file("wal"), wal).unwrap();
    }
}

/// The records as they were at some moment.
pub enum Backup {
    Files(Vec<u8>, Vec<u8>),
    Base(Box<Base>),
}

impl Folder {
    /// While nobody has it open.
    pub fn back_up(&mut self) -> Backup {
        match &mut self.1 {
            Some(base) => Backup::Base(Box::new(base.twin().unwrap())),
            None => {
                let (snapshot, wal) = self.bytes();
                Backup::Files(snapshot, wal)
            }
        }
    }

    pub fn put_back(&mut self, backup: Backup) {
        match backup {
            Backup::Files(snapshot, wal) => self.put(&snapshot, &wal),
            Backup::Base(base) => self.1 = Some(*base),
        }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// All tables with their columns, but not who has them.
fn contents(base: &Base) -> Vec<u8> {
    let mut client = mpg::Client::connect(&base.place).unwrap();
    let tables = "select table_schema || '.\"' || table_name || '\"' from information_schema.tables \
                  where table_schema like 'madang%' and table_name <> 'state' order by 1";
    let mut all = String::new();
    for row in client.simple(tables).unwrap() {
        let table = row[0].clone().unwrap();
        let rows = client.simple(&format!(
            "select to_json(t) from {table} t order by 1::text"
        ));
        all.push_str(&format!("{table} {:?}\n", rows.unwrap()));
    }
    let commits = client.simple("select commits from madang_meta.state");
    all.push_str(&format!("{:?}", commits.unwrap()));
    all.into_bytes()
}

pub fn dump(db: &mut Db) -> String {
    db.run(&Ctx::system(), |tx| tx.dump()).unwrap()
}

/// A few transactions, with the length of the log and all records after each.
pub fn history(folder: &Folder) -> Vec<(usize, String)> {
    let mut shop = fill(folder.open(builder().unwrap()).unwrap()).unwrap();
    let (tea, cup, lee) = (shop.tea, shop.cup, shop.lee);
    let mut states = Vec::new();
    let mut note = |shop: &mut Shop| states.push((folder.len("wal"), shop.dump().unwrap()));
    note(&mut shop);
    let id = shop.order(&[(tea, 2)]).unwrap();
    note(&mut shop);
    shop.run(|tx| {
        tx.write(
            "shop.order",
            &[id],
            vals! { "line_ids" => vec![line(cup, 1)], "state" => "open" },
        )
    })
    .unwrap();
    note(&mut shop);
    shop.run(|tx| {
        tx.create(
            "shop.tag",
            vals! { "name" => "단골", "partner_ids" => vec![lee] },
        )?;
        tx.delete("shop.order", &[id])
    })
    .unwrap();
    note(&mut shop);
    states
}

#[test]
fn a_log_that_ends_anywhere_gives_the_last_complete_transaction() {
    let folder = Folder::new("cut");
    let states = history(&folder);
    let (snapshot, wal) = folder.bytes();
    assert_eq!(wal.len(), states[3].0);
    for end in states[0].0..=wal.len() {
        folder.put(&snapshot, &wal[..end]);
        let mut db = folder.open(builder().unwrap()).unwrap();
        let (len, state) = states.iter().rev().find(|(len, _)| *len <= end).unwrap();
        assert!(dump(&mut db) == *state, "cut at {end}");
        assert_eq!(folder.len("wal"), *len, "the rest is gone");
        if end % 97 == 0 || states.iter().any(|(len, _)| len.abs_diff(end) < 2) {
            db.audit().unwrap();
            // Work goes on from there, and is found again.
            db.run(&Ctx::system(), |tx| {
                tx.create("shop.tag", vals! { "name" => "뒤" })
            })
            .unwrap();
            let after = dump(&mut db);
            drop(db);
            let mut db = folder.open(builder().unwrap()).unwrap();
            assert!(dump(&mut db) == after, "cut at {end}");
        }
    }
}

#[test]
fn a_changed_byte_never_goes_unnoticed() {
    let folder = Folder::new("flip");
    let states = history(&folder);
    let (snapshot, wal) = folder.bytes();
    for place in (states[1].0..wal.len()).step_by(7) {
        let mut bad = wal.clone();
        bad[place] ^= 0x20;
        folder.put(&snapshot, &bad);
        let opened = folder.open(builder().unwrap());
        if place < states[2].0 {
            // Confirmed transactions come after it, so this isn't a crash.
            assert!(refused(opened).contains("손상"), "{place}");
            assert_eq!(folder.bytes().1, bad, "nothing is thrown away");
        } else {
            assert!(dump(&mut opened.unwrap()) == states[2].1, "{place}");
        }
    }
    for place in (0..snapshot.len()).step_by(211) {
        let mut bad = snapshot.clone();
        bad[place] ^= 1;
        folder.put(&bad, &wal);
        assert!(
            refused(folder.open(builder().unwrap())).contains("손상"),
            "{place}"
        );
    }
    for end in [0, 10, snapshot.len() / 2, snapshot.len() - 1] {
        folder.put(&snapshot[..end], &wal);
        assert!(
            refused(folder.open(builder().unwrap())).contains("손상"),
            "{end}"
        );
    }
}

#[test]
fn a_missing_transaction_is_noticed() {
    let folder = Folder::new("gap");
    let states = history(&folder);
    let (snapshot, wal) = folder.bytes();
    let gap = [&wal[..states[1].0], &wal[states[2].0..]].concat();
    folder.put(&snapshot, &gap);
    assert!(refused(folder.open(builder().unwrap())).contains("빠져"));
    // The log alone isn't enough either.
    folder.put(&snapshot, &wal);
    fs::remove_file(folder.file("snapshot")).unwrap();
    assert!(refused(folder.open(builder().unwrap())).starts_with("storage:"));
}

#[test]
fn a_crash_around_a_snapshot() {
    let folder = Folder::new("snapshot");
    let states = history(&folder);
    let (old, wal) = folder.bytes();
    let mut db = folder.open(builder().unwrap()).unwrap();
    db.checkpoint().unwrap();
    drop(db);
    let (new, empty) = folder.bytes();
    assert!(empty.is_empty());
    // The new snapshot is there, and the log not emptied yet: nothing happens twice.
    // Or half of the new snapshot was written next to the old one.
    for (snapshot, log, rest) in [
        (&new, &wal, &wal),
        (&new, &empty, &empty),
        (&old, &wal, &wal),
    ] {
        folder.put(snapshot, log);
        fs::write(folder.file("snapshot.new"), &new[..new.len() / 2]).unwrap();
        let mut db = folder.open(builder().unwrap()).unwrap();
        assert!(dump(&mut db) == states[3].1);
        assert_eq!(folder.len("wal"), rest.len());
        db.run(&Ctx::system(), |tx| {
            tx.create("shop.tag", vals! { "name" => "뒤" })
        })
        .unwrap();
        let after = dump(&mut db);
        drop(db);
        assert!(dump(&mut folder.open(builder().unwrap()).unwrap()) == after);
    }
}

#[test]
fn a_refused_transaction_is_not_in_the_log() {
    let folder = Folder::new("refused");
    let mut shop = fill(folder.open(builder().unwrap()).unwrap()).unwrap();
    let before = (folder.len("wal"), shop.dump().unwrap());
    assert!(shop.run(|tx| tx.create("shop.order", vals! {})).is_err());
    // One that only reads isn't either.
    shop.run(|tx| tx.search("shop.partner", Domain::All))
        .unwrap();
    assert_eq!((folder.len("wal"), shop.dump().unwrap()), before);
}

#[test]
fn only_one_process_at_a_time() {
    let folder = Folder::new("lock");
    let db = folder.open(builder().unwrap()).unwrap();
    assert!(refused(folder.open(builder().unwrap())).contains("다른 프로세스"));
    drop(db);
    folder.open(builder().unwrap()).unwrap();
}

#[test]
fn a_folder_that_cannot_be_used_is_named() {
    let folder = Folder::new("named");
    drop(folder.open(builder().unwrap()).unwrap());
    let below = folder.file("lock").join("data");
    let opened = Db::open(&below, builder().unwrap().build().unwrap(), clock());
    assert!(refused(opened).contains(&below.display().to_string()));
}

#[test]
fn nobody_else_can_read_the_files() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new("private");
    drop(folder.open(builder().unwrap()).unwrap());
    for name in ["snapshot", "wal", "lock"] {
        let mode = fs::metadata(folder.file(name))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0, "{name}");
    }
}

/// Works until something fails. Gives all records after the last confirmed transaction, and after the one that failed,
/// if one did.
fn work_with(folder: &Folder, fault: Fault) -> (Db, String, Option<String>) {
    let mut db = folder.open(builder().unwrap()).unwrap();
    let mut confirmed = dump(&mut db);
    db.simulate(fault);
    for name in ["하나", "둘", "셋"] {
        let mut wanted = String::new();
        let result = db.run(&Ctx::system(), |tx| {
            tx.create("shop.tag", vals! { "name" => name })?;
            wanted = tx.dump()?;
            Ok(())
        });
        if result.is_err() {
            assert_eq!(dump(&mut db), confirmed, "{fault:?}: taken back in memory");
            return (db, confirmed, Some(wanted));
        }
        confirmed = wanted;
        // Whether a snapshot can be written or not, no record depends on it.
        let _ = db.checkpoint();
        assert_eq!(dump(&mut db), confirmed, "{fault:?}");
    }
    (db, confirmed, None)
}

#[test]
fn a_disk_that_fails_for_a_moment_loses_nothing_confirmed() {
    let folder = Folder::new("moment");
    history(&folder);
    let (snapshot, wal) = folder.bytes();
    let mut failures = 0;
    for step in 0..60 {
        folder.put(&snapshot, &wal);
        let (mut db, confirmed, failed) = work_with(&folder, Fault::At(step));
        failures += usize::from(failed.is_some());
        // Where the end of the log is known, work goes on. Otherwise every write is refused until a restart.
        let next = db.run(&Ctx::system(), |tx| {
            tx.create("shop.tag", vals! { "name" => "뒤" })
        });
        let now = dump(&mut db);
        assert_eq!(next.is_ok(), now != confirmed);
        drop(db);
        let mut db = folder.open(builder().unwrap()).unwrap();
        assert!(dump(&mut db) == now, "{step}");
        db.audit().unwrap();
        db.run(&Ctx::system(), |tx| {
            tx.create("shop.tag", vals! { "name" => "다시" })
        })
        .unwrap();
    }
    assert!(
        failures >= 6,
        "a write and a sync for each transaction: {failures}"
    );
}

#[test]
fn a_machine_that_stops_at_any_step_loses_nothing_confirmed() {
    let folder = Folder::new("stop");
    history(&folder);
    let (snapshot, wal) = folder.bytes();
    for step in 0..60 {
        folder.put(&snapshot, &wal);
        let (db, confirmed, failed) = work_with(&folder, Fault::From(step));
        drop(db);
        let mut db = folder.open(builder().unwrap()).unwrap();
        let found = dump(&mut db);
        // What was written but not confirmed may be there, if it is complete.
        assert!(
            found == confirmed || Some(&found) == failed.as_ref(),
            "{step}"
        );
        db.audit().unwrap();
    }
}

#[test]
fn a_snapshot_that_failed_is_not_tried_again_at_once() {
    let big = "가".repeat(1_000_000);
    for more in [0, 6] {
        let folder = Folder::new("full");
        let mut db = folder.open(builder().unwrap()).unwrap();
        let old = folder.len("snapshot");
        let write = |db: &mut Db, text: &str| {
            db.run(&Ctx::system(), |tx| tx.set_setting("big", text))
                .unwrap();
        };
        // Texts of 3 MB, not yet enough for a snapshot. This one fails at its first write, after two steps for the log.
        for round in 0..5 {
            write(&mut db, &format!("{round}{big}"));
        }
        db.simulate(Fault::At(2));
        assert!(refused(db.checkpoint()).contains("fault"));
        assert!(!folder.file("snapshot.new").exists());
        // The disk works again and the log is long enough, but it isn't worth to try again before as much has come again.
        write(&mut db, &big);
        for round in 0..more {
            write(&mut db, &format!("{round}{big}"));
        }
        write(&mut db, "조금");
        let state = dump(&mut db);
        drop(db);
        assert_eq!(folder.len("snapshot") > old, more > 0, "{more}");
        assert_eq!(folder.file("wal.next").exists(), more == 0, "{more}");
        if more == 0 {
            let logged = folder.len("wal").saturating_add(folder.len("wal.next"));
            assert!(logged > 16 * 1024 * 1024, "only {logged} bytes");
        }
        assert!(dump(&mut folder.open(builder().unwrap()).unwrap()) == state);
    }
}
