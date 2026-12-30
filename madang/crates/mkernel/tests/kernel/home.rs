//! Records in files or in PostgreSQL, and the way from one to the other. These need a server: `tools/postgres-tests.sh`.

use crate::crash::{Folder, dump};
use crate::postgres::{ALL, Relay};
use crate::shop::{builder, clock, fill, refused};
use mbase::Res;
use mkernel::*;
use mpg::testing::Base;
use std::fs;
use std::sync::atomic::Ordering;

struct Trial {
    folder: Folder,
    base: Base,
    files: Home,
    postgres: Home,
}

fn trial(name: &str) -> Trial {
    let folder = Folder::new(name);
    let base = Base::new().unwrap();
    Trial {
        files: Home::new(folder.path(), None),
        postgres: Home::new(folder.path(), Some(base.place.clone())),
        folder,
        base,
    }
}

fn open(home: &Home) -> Res<Db> {
    home.open(builder()?.build()?, clock())
}

impl Trial {
    /// Two orders, one of them only in the log.
    fn filled(&self) -> String {
        let mut shop = fill(open(&self.files).unwrap()).unwrap();
        let tea = shop.tea;
        shop.order(&[(tea, 2)]).unwrap();
        shop.db.checkpoint().unwrap();
        shop.order(&[(tea, 3)]).unwrap();
        shop.dump().unwrap()
    }

    fn mark(&self) -> String {
        fs::read_to_string(self.folder.file("postgres")).unwrap()
    }
}

#[test]
#[ignore = "needs PostgreSQL"]
fn there_and_back_again() {
    let trial = trial("there");
    let before = trial.filled();
    let to = trial.folder.file("old");
    assert!(trial.postgres.move_to_postgres(&to).unwrap() > 5);
    assert!(to.join("snapshot").exists() && !trial.folder.file("snapshot").exists());
    assert_eq!(dump(&mut open(&trial.postgres).unwrap()), before);
    // Whoever forgets the option doesn't begin with nothing.
    assert!(refused(open(&trial.files)).contains("--database"));
    assert!(trial.postgres.move_to_postgres(&to).is_err());

    trial.postgres.move_to_files().unwrap();
    assert_eq!(dump(&mut open(&trial.files).unwrap()), before);
    assert!(refused(open(&trial.postgres)).contains("--move-to-postgres"));
    // What is there isn't overwritten.
    assert!(trial.postgres.move_to_postgres(&to).is_err());
    assert_eq!(dump(&mut open(&trial.files).unwrap()), before);
}

#[test]
#[ignore = "needs PostgreSQL"]
fn a_move_that_was_cut_off_can_be_done_again() {
    let trial = trial("cut-move");
    let before = trial.filled();
    let to = trial.folder.file("old");
    let files = trial.folder.bytes();
    trial.postgres.move_to_postgres(&to).unwrap();
    // As if it had ended just before the database began to count.
    fs::rename(to.join("snapshot"), trial.folder.file("snapshot")).unwrap();
    fs::rename(to.join("wal"), trial.folder.file("wal")).unwrap();
    let begun = trial.mark().replace("valid", "begun");
    fs::write(trial.folder.file("postgres"), begun).unwrap();
    assert_eq!(trial.folder.bytes(), files);
    assert!(refused(open(&trial.postgres)).contains("--move-to-postgres"));
    // The work can go on with the files, and then they count.
    let mut db = open(&trial.files).unwrap();
    db.run(&Ctx::system(), |tx| {
        tx.create("shop.partner", vals! { "name" => "새 손님" })
    })
    .unwrap();
    let after = dump(&mut db);
    assert_ne!(after, before);
    drop(db);
    trial.postgres.move_to_postgres(&to).unwrap();
    assert_eq!(dump(&mut open(&trial.postgres).unwrap()), after);
}

#[test]
#[ignore = "needs PostgreSQL"]
fn only_the_right_folder_and_the_right_database() {
    let one = trial("one");
    let two = trial("two");
    drop(open(&one.postgres).unwrap());
    drop(open(&two.postgres).unwrap());
    let mixed = Home::new(one.folder.path(), Some(two.base.place.clone()));
    assert!(refused(open(&mixed)).contains("다른 자료 폴더"));
    let new = Folder::new("new-folder");
    let new = Home::new(new.path(), Some(one.base.place.clone()));
    assert!(refused(open(&new)).contains("다른 자료 폴더"));
    // A wrong name leads to an empty database, and that isn't taken for the books.
    let empty = Base::new().unwrap();
    let mixed = Home::new(one.folder.path(), Some(empty.place.clone()));
    assert!(refused(open(&mixed)).contains("자료가 없습니다"));
    // Two programs with the same folder.
    let db = open(&one.postgres).unwrap();
    assert!(refused(open(&one.postgres)).contains("다른 프로세스"));
    assert!(one.postgres.move_to_files().is_err());
    drop(db);
    open(&one.postgres).unwrap().compare().unwrap();
}

/// A first start that ended before it was complete.
#[test]
#[ignore = "needs PostgreSQL"]
fn a_first_start_that_was_cut_off_goes_on() {
    let trial = trial("first");
    let mut shop = fill(open(&trial.postgres).unwrap()).unwrap();
    let before = shop.dump().unwrap();
    drop(shop);
    let begun = trial.mark().replace("valid", "begun");
    fs::write(trial.folder.file("postgres"), begun).unwrap();
    assert_eq!(dump(&mut open(&trial.postgres).unwrap()), before);
    assert!(trial.mark().starts_with("valid"));
}

#[test]
#[ignore = "needs PostgreSQL"]
fn an_older_copy_with_other_models_comes_back() {
    let mut trial = trial("older");
    trial.filled();
    trial
        .postgres
        .move_to_postgres(&trial.folder.file("old"))
        .unwrap();
    let mut db = open(&trial.postgres).unwrap();
    let before = dump(&mut db);
    let copy = trial.folder.file("copy");
    db.twin(&copy).unwrap().write().unwrap();
    drop(db);

    let mut b = builder().unwrap();
    b.model("shop.shelf", "선반")
        .field("name", text("이름"))
        .done()
        .unwrap();
    b.extend("shop.order")
        .field("shelf", text("선반").default("가"))
        .done()
        .unwrap();
    let mut db = trial.postgres.open(b.build().unwrap(), clock()).unwrap();
    db.run(&Ctx::system(), |tx| {
        tx.create("shop.shelf", vals! { "name" => "하나" })
    })
    .unwrap();
    // Somebody's rights to the views must not go with the way back.
    let count = "select count(*)::text from madang_read.\"shop.shelf\"";
    assert_eq!(
        trial.base.client.simple(count).unwrap()[0][0].as_deref(),
        Some("1")
    );
    drop(db);
    for _ in 0..2 {
        trial.postgres.put_back(&copy.join("snapshot")).unwrap();
        assert!(trial.base.client.simple(count).is_err());
    }
    let mut db = open(&trial.postgres).unwrap();
    assert_eq!(dump(&mut db), before);
    db.audit().unwrap();
}

#[test]
#[ignore = "needs PostgreSQL"]
fn who_only_reads_sees_no_secrets_and_changes_nothing() {
    let mut base = Base::new().unwrap();
    let mut db = Db::open_in_postgres(
        base.place.clone(),
        builder().unwrap().build().unwrap(),
        clock(),
    )
    .unwrap();
    db.run(&Ctx::system(), |tx| {
        tx.create(
            "res.users",
            vals! { "name" => "김", "login" => "kim", "password" => "s3cret" },
        )
    })
    .unwrap();
    let role = format!("reader_{}", base.place.database);
    let password = base.place.password.clone();
    let _ = base
        .client
        .simple(&format!("create role {role} login password '{password}'"));
    // What docs/POSTGRES.md says.
    base.client
        .simple(&format!(
            "grant usage on schema madang_read to {role}; grant select on all tables in schema madang_read to {role}; \
             alter default privileges in schema madang_read grant select on tables to {role}"
        ))
        .unwrap();
    db.run(&Ctx::system(), |tx| tx.set_setting("test.key", "s3cret"))
        .unwrap();
    let place = PostgresPlace {
        user: role.clone(),
        ..base.place.clone()
    };
    let mut reader = mpg::Client::connect(&place).unwrap();
    let logins = reader
        .simple("select login from madang_read.\"res.users\"")
        .unwrap();
    assert!(logins.contains(&vec![Some("kim".to_string())]));
    for sql in [
        "select password from madang_read.\"res.users\"",
        "select password from madang.\"res.users\"",
        "select value from madang_read.\"ir.setting\"",
        "select subject from madang_read.\"mail.message\"",
        "select subject from madang.\"mail.message\"",
        "select * from madang_meta.state",
        "update madang_read.\"res.users\" set login = 'x'",
        "delete from madang_read.\"res.users\"",
        "insert into madang.\"res.users\" (id) values (99)",
        "select madang_meta.step(0, 0, 0)",
        "create table madang_read.mine (id int)",
    ] {
        assert!(reader.simple(sql).is_err(), "{sql}");
    }
    let all = reader
        .simple("select to_json(t)::text from madang_read.\"res.users\" t")
        .unwrap();
    assert!(!format!("{all:?}").contains("s3cret"));
    let settings = reader
        .simple("select to_json(t)::text from madang_read.\"ir.setting\" t")
        .unwrap();
    let settings = format!("{settings:?}");
    assert!(settings.contains("test.key") && !settings.contains("s3cret"));
    let changes = reader
        .simple("select \"new\" from madang_read.\"mail.log.change\"")
        .unwrap();
    assert!(!format!("{changes:?}").contains("s3cret"));
    let views = "select count(*)::text from pg_views where schemaname = 'madang_read' and viewname like 'mail.%'";
    let views = base.client.simple(views).unwrap();
    assert_eq!(views, [[Some("2".to_string())]]);
    drop(db);

    // A view that has to change is made again, and may still be read.
    let mut b = builder().unwrap();
    b.extend("res.users")
        .field("nick", text("별명"))
        .done()
        .unwrap();
    let db = Db::open_in_postgres(base.place.clone(), b.build().unwrap(), clock()).unwrap();
    reader
        .simple("select nick from madang_read.\"res.users\"")
        .unwrap();
    drop(db);
    base.client
        .simple(&format!("drop owned by {role}; drop role {role}"))
        .unwrap();
}

/// The connection breaks at one point after the other: all is as it was before or after, and the next try completes it.
#[test]
#[ignore = "needs PostgreSQL"]
fn a_way_back_that_breaks_is_nothing_or_all() {
    let trial = trial("breaks");
    trial.filled();
    let relay = Relay::new(trial.base.place.address);
    let place = PostgresPlace {
        address: relay.address,
        patience_secs: 3,
        ..trial.base.place.clone()
    };
    let shaky = Home::new(trial.folder.path(), Some(place));
    let to = trial.folder.file("old");
    let mut broken = 0;
    for point in (700..).step_by(4_000) {
        relay.rules.left.store(point, Ordering::SeqCst);
        let moved = shaky.move_to_postgres(&to);
        relay.rules.left.store(ALL, Ordering::SeqCst);
        if moved.is_ok() {
            break;
        }
        broken += 1;
        // The files still count, whatever the database has.
        assert!(trial.folder.file("snapshot").exists() && trial.mark().starts_with("begun"));
    }
    assert!(broken > 3, "{broken}");
    let mut db = open(&trial.postgres).unwrap();
    let old = dump(&mut db);
    let copy = trial.folder.file("copy");
    db.twin(&copy).unwrap().write().unwrap();
    let id = db
        .run(&Ctx::system(), |tx| {
            tx.create("shop.partner", vals! { "name" => "새 손님" })
        })
        .unwrap();
    assert!(id > 0);
    let new = dump(&mut db);
    drop(db);
    let mut broken = 0;
    for point in (700..).step_by(4_000) {
        relay.rules.left.store(point, Ordering::SeqCst);
        let back = shaky.put_back(&copy.join("snapshot"));
        relay.rules.left.store(ALL, Ordering::SeqCst);
        let now = dump(&mut open(&trial.postgres).unwrap());
        if back.is_ok() {
            assert_eq!(now, old);
            break;
        }
        broken += 1;
        assert!(now == new || now == old, "{point}");
    }
    assert!(broken > 3, "{broken}");
}
