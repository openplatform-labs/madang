//! An old backup is put back, while a connector goes on with its own record of what it has done.

use crate::crash::Folder;
use crate::post::{Post, WISH, builder, post, post_in};
use crate::shop::refused;
use mbase::{Json, Res};
use mkernel::*;

/// The connector: what it has written down, and what has really gone, by the mark.
#[derive(Default)]
struct Porter {
    record: Record,
    gone: Vec<(i64, String)>,
}

impl Porter {
    /// As `mprogram` does it: the record first, and nothing else if that doesn't fit.
    fn come<T, F: FnOnce(&mut Tx, i64) -> Res<T>>(
        &self,
        post: &mut Post,
        is_carrying: bool,
        work: F,
    ) -> Result<T, String> {
        let record = self.record.clone();
        post.come(|tx, it| {
            Ok(match tx.check_record(it, &record, is_carrying)? {
                Some(why) => Err(why),
                None => Ok(work(tx, it)?),
            })
        })
        .unwrap_or_else(|error| panic!("{error}"))
    }

    fn carry(&mut self, post: &mut Post) -> Result<usize, String> {
        let parcels = self.come(post, true, |tx, it| tx.take_messages(it, 10))?;
        for parcel in &parcels {
            self.record.out = Some(sent(parcel));
            self.gone.push((parcel.no, parcel.mark.clone()));
        }
        for parcel in &parcels {
            let which = (parcel.no, parcel.mark.as_str(), parcel.attempt);
            assert!(self.come(post, true, |tx, it| tx.end_parcel(it, which, End::Sent, ""))?);
        }
        Ok(parcels.len())
    }

    fn bring(&mut self, post: &mut Post, key: &str) -> Result<Received, String> {
        let wish = Json::parse(WISH).unwrap_or(Json::Null);
        let done = self.come(post, false, |tx, it| {
            tx.receive(it, "shop.wish", key, &wish)
        })?;
        self.record.received = Some(("shop.wish".to_string(), key.to_string()));
        Ok(done)
    }

    fn is_once(&self) -> bool {
        let mut gone = self.gone.clone();
        gone.sort();
        gone.dedup();
        gone.len() == self.gone.len()
    }
}

fn sent(parcel: &Parcel) -> Sent {
    Sent {
        no: parcel.no,
        mark: parcel.mark.clone(),
        attempt: parcel.attempt,
    }
}

fn open(folder: &Folder) -> Db {
    folder.open(builder()).unwrap()
}

fn nothing() -> Db {
    Db::for_tests(builder().build().unwrap(), crate::shop::clock()).unwrap()
}

/// Puts the backup of `folder` back under the same connector.
fn go_back(post: &mut Post, folder: &mut Folder, backup: crate::crash::Backup) {
    post.shop.db = nothing();
    folder.put_back(backup);
    post.shop.db = open(folder);
}

fn stopped(post: &mut Post) -> bool {
    let connection = post.connection;
    post.shop
        .run(|tx| tx.datetime("ir.connection", connection, "stopped"))
        .unwrap()
        .is_some()
}

fn reopen(post: &mut Post) {
    let connection = post.connection;
    let admin = post.shop.user("opener", &["base.system"]).unwrap();
    post.shop
        .db
        .run(&Ctx::admin(admin), |tx| tx.reopen_connection(connection))
        .unwrap();
}

/// Whether the letter waited at the time of the backup or was written later, and whatever came meanwhile.
#[test]
fn nothing_goes_again_after_an_old_backup() {
    for (name, waits, writes_later) in [
        ("waiting", 3, 0),
        ("later", 0, 3),
        ("both", 2, 2),
        ("one", 1, 0),
    ] {
        let mut folder = Folder::either(&format!("backup-{name}"));
        let mut post = post_in(open(&folder));
        let mut porter = Porter::default();
        // Something has gone before the backup too.
        post.send().unwrap();
        assert_eq!(porter.carry(&mut post), Ok(1));
        for _ in 0..waits {
            post.send().unwrap();
        }
        post.shop.db = nothing();
        let backup = folder.back_up();
        post.shop.db = open(&folder);
        for _ in 0..writes_later {
            post.send().unwrap();
        }
        assert_eq!(porter.carry(&mut post), Ok(waits + writes_later));

        go_back(&mut post, &mut folder, backup);
        // People work on before the connector comes, so that the numbers are taken by others.
        for _ in 0..5 {
            post.send().unwrap();
        }
        let why = porter.carry(&mut post).unwrap_err();
        assert!(why.contains("옛 백업"), "{name}: {why}");
        assert!(stopped(&mut post) && porter.is_once(), "{name}");
        // It neither takes nor brings anything until somebody has looked.
        assert!(porter.carry(&mut post).is_err() && porter.bring(&mut post, "m").is_err());
        let around = post.come(|tx, it| tx.take_messages(it, 10));
        assert!(refused(around).starts_with("access:"));

        let gone = porter.gone.clone();
        let missing = post.come(|tx, it| tx.compare_sent(it, &gone)).unwrap();
        assert_eq!(missing, writes_later, "{name}");
        reopen(&mut post);
        // The same record is no reason to stop again.
        assert_eq!(porter.carry(&mut post), Ok(0), "{name}");
        post.wait(10_000);
        assert_eq!(porter.carry(&mut post), Ok(0), "{name}");
        let left = post.shop.run(|tx| {
            let count = |state: &str| field("state").eq(state);
            Ok((
                tx.count("mail.outbox", count("sent"))?,
                tx.count("mail.outbox", count("unsure"))?,
            ))
        });
        assert_eq!(left.unwrap(), (1 + waits, 5), "{name}");
        // From here on it works as before.
        post.send().unwrap();
        assert_eq!(porter.carry(&mut post), Ok(1), "{name}");
        assert!(porter.is_once());
    }
}

#[test]
fn what_came_after_the_backup_comes_again_with_its_key() {
    let mut folder = Folder::either("backup-in");
    let mut post = post_in(open(&folder));
    let mut porter = Porter::default();
    porter.bring(&mut post, "m1").unwrap();
    post.shop.db = nothing();
    let backup = folder.back_up();
    post.shop.db = open(&folder);
    porter.bring(&mut post, "m2").unwrap();
    porter.bring(&mut post, "m3").unwrap();
    go_back(&mut post, &mut folder, backup);
    assert!(
        porter
            .bring(&mut post, "m4")
            .unwrap_err()
            .contains("옛 백업")
    );
    reopen(&mut post);
    let before = post.count("shop.order");
    for key in ["m1", "m2", "m3", "m4", "m2"] {
        porter.bring(&mut post, key).unwrap();
    }
    assert_eq!(post.count("shop.order"), before + 3);
}

/// Without a backup that was put back, the connection must not stop.
#[test]
fn an_honest_connector_never_stops() {
    let mut post = post();
    let mut porter = Porter::default();
    let take = |porter: &Porter, post: &mut Post| {
        porter
            .come(post, true, |tx, it| tx.take_messages(it, 10))
            .unwrap()
    };
    // The first answers get lost before it has written anything down.
    for _ in 0..3 {
        post.send().unwrap();
        assert_eq!(take(&porter, &mut post).len(), 1);
    }
    post.send().unwrap();
    porter.carry(&mut post).unwrap();
    // Later ones too, so the record is older than what is here.
    for _ in 0..3 {
        post.send().unwrap();
        assert_eq!(take(&porter, &mut post).len(), 1);
    }
    // What goes again has had another try since.
    post.send().unwrap();
    let first = take(&porter, &mut post)[0].clone();
    porter.record.out = Some(sent(&first));
    assert!(post.end(&first, End::Failed));
    post.wait(2);
    let second = take(&porter, &mut post)[0].clone();
    assert_eq!((second.no, second.attempt), (first.no, 2));
    take(&porter, &mut post);
    porter.record.out = Some(sent(&second));
    assert!(post.end(&second, End::Sent));
    // The letter goes away with its document.
    let order = post.order;
    post.shop
        .run(|tx| tx.delete("shop.order", &[order]))
        .unwrap();
    take(&porter, &mut post);
    assert!(!stopped(&mut post));
}

#[test]
fn a_connector_without_its_record_stops() {
    let mut post = post();
    let mut porter = Porter::default();
    post.send().unwrap();
    porter.carry(&mut post).unwrap();
    post.send().unwrap();
    // The first call with the record comes after it was written down.
    porter.record = Record::default();
    // Or what it brings has only overtaken its first parcel. That does no harm.
    assert!(porter.bring(&mut post, "early").is_ok());
    porter.record = Record::default();
    let why = porter.carry(&mut post).unwrap_err();
    assert!(why.contains("기록을 잃었습니다"), "{why}");
    assert_eq!(post.state(), State::Unsure);
    reopen(&mut post);
    assert_eq!(porter.carry(&mut post), Ok(0));
    post.send().unwrap();
    assert_eq!(porter.carry(&mut post), Ok(1));
}

#[test]
fn a_record_that_is_made_up_stops_the_connection() {
    let known = |post: &mut Post| {
        post.send().unwrap();
        sent(&post.take()[0])
    };
    let changes: [fn(&mut Sent); 3] = [
        |it| it.no += 100,
        |it| it.mark = "0".repeat(32),
        |it| it.attempt += 1,
    ];
    for change in changes {
        let mut post = post();
        let mut out = known(&mut post);
        change(&mut out);
        let porter = Porter {
            record: Record {
                out: Some(out),
                received: None,
            },
            gone: Vec::new(),
        };
        let taken = porter.come(&mut post, true, |tx, it| tx.take_messages(it, 10));
        assert!(taken.is_err() && stopped(&mut post));
    }
}

#[test]
fn only_an_administrator_opens_it_again() {
    let mut post = post();
    let (connection, clerk) = (post.connection, post.clerk);
    let porter = Porter {
        record: Record {
            out: None,
            received: Some(("shop.wish".to_string(), "never".to_string())),
        },
        gone: Vec::new(),
    };
    let open = |tx: &mut Tx| tx.reopen_connection(connection);
    assert!(refused(post.shop.run(open)).starts_with("invalid:"));
    // Nothing is compared for a connection that works.
    let early = post.come(|tx, it| tx.compare_sent(it, &[]));
    assert!(refused(early).starts_with("invalid:"));
    assert!(
        porter
            .come(&mut post, true, |tx, it| tx.take_messages(it, 10))
            .is_err()
    );
    assert!(refused(post.shop.db.run(&Ctx::user(clerk), open)).starts_with("access:"));
    let own = post.come(|tx, it| tx.reopen_connection(it));
    assert!(refused(own).starts_with("access:"));
    let foreign = post
        .shop
        .db
        .run(&Ctx::user(clerk), |tx| tx.compare_sent(connection, &[]));
    assert!(refused(foreign).starts_with("access:"));
    assert!(stopped(&mut post));
}

/// The backup also has the tokens that were ended after it.
#[test]
fn no_old_token_opens_anything_after_the_first_start() {
    let mut folder = Folder::either("backup-token");
    let mut post = post_in(open(&folder));
    post.send().unwrap();
    post.shop.db = nothing();
    let backup = folder.back_up();
    post.shop.db = open(&folder);
    let (id, old) = (post.connection, post.token.clone());
    let new = post.shop.run(|tx| tx.new_token(id)).unwrap();
    let opens = |post: &mut Post, token: &str| {
        let found = post.shop.run(|tx| tx.connected(id, token));
        found.unwrap().is_some()
    };
    assert!(opens(&mut post, &new) && !opens(&mut post, &old));
    go_back(&mut post, &mut folder, backup);
    assert!(opens(&mut post, &old), "this is what the option is for");
    let clerk = Ctx::user(post.clerk);
    let foreign = post.shop.db.run(&clerk, |tx| tx.close_connections());
    assert!(refused(foreign).starts_with("access:"));
    assert_eq!(post.shop.run(|tx| tx.close_connections()).unwrap(), 1);
    assert!(!opens(&mut post, &old) && !opens(&mut post, &new));
    assert_eq!(post.state(), State::Unsure);
    post.token = post.shop.run(|tx| tx.new_token(id)).unwrap();
    assert_eq!(Porter::default().carry(&mut post), Ok(0));
}

#[test]
fn one_connection_sends_for_a_company() {
    let mut post = post();
    let first = post.connection;
    let second = |tx: &mut Tx| {
        let tasks = tx.search("ir.task", field("name").starts_with("send/"))?;
        let vals = vals! { "name" => "둘째 우체국", "task_ids" => tasks };
        tx.create("ir.connection", vals)
    };
    assert!(refused(post.shop.run(second)).contains("연결 하나만"));
    post.shop
        .run(|tx| {
            // Any number may bring the same.
            let tasks = tx.search("ir.task", field("name").starts_with("receive/"))?;
            let vals = vals! { "name" => "우편함", "task_ids" => tasks };
            tx.create("ir.connection", vals)?;
            tx.set("ir.connection", first, "active", false)?;
            second(tx)
        })
        .unwrap();
    let back = post
        .shop
        .run(|tx| tx.set("ir.connection", first, "active", true));
    assert!(refused(back).contains("연결 하나만"));
}
