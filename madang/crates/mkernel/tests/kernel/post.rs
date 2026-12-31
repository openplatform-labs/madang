//! What goes out and comes in by way of a connection: once, or not at all.

use crate::crash::Folder;
use crate::messages::{SECRET, connect, connect_for, declared, letter};
use crate::postgres::{ALL, Relay};
use crate::shop::{NOW, Shop, clock, fill, refused};
use mbase::{Clock, DateTime, Error, Json, Res};
use mkernel::*;
use mpg::testing::Base;
use std::sync::atomic::Ordering;

/// A letter becomes an order of the partner whose address it comes from.
pub fn builder() -> Builder {
    let mut b = declared();
    b.receive(
        Receiver::new("shop.wish", "주문하는 편지", take_wish)
            .required("sender", PartKind::Line)
            .part("subject", PartKind::Line)
            .part("body", PartKind::Text)
            .part("count", PartKind::Whole),
    );
    b
}

fn take_wish(tx: &mut Tx, parts: &Vals) -> Res<(String, i64)> {
    let sender = parts.text("sender");
    let from = field("email").eq(sender.as_str());
    let Some(partner) = tx.find("shop.partner", from)? else {
        return Err(Error::Invalid("모르는 주소입니다.".to_string()));
    };
    let vals = vals! { "partner_id" => partner, "note" => parts.text("subject") };
    let order = tx.create("shop.order", vals)?;
    let came = Letter {
        way: Way::In,
        other: sender,
        subject: parts.text("subject"),
        body: parts.text("body"),
    };
    tx.add_message("shop.order", order, &came)?;
    if parts.text("body").contains("저절로 답하기") {
        tx.add_message("shop.order", order, &letter(Way::Out))?;
    }
    Ok(("shop.order".to_string(), order))
}

pub struct Post {
    pub shop: Shop,
    pub order: i64,
    pub clerk: i64,
    pub connection: i64,
    pub token: String,
}

pub fn post_in(db: Db) -> Post {
    let mut shop = fill(db).unwrap();
    let tea = shop.tea;
    let order = shop.order(&[(tea, 1)]).unwrap();
    let clerk = shop.user("mouth", &["shop.mouth"]).unwrap();
    let (connection, token) = connect(&mut shop, None);
    shop.run(|tx| {
        let account = tx.link("ir.connection", connection, "user_id")?.unwrap();
        let groups = tx.search("res.groups", field("code").eq("shop.mouth"))?;
        tx.write("res.users", &[account], vals! { "group_ids" => groups })
    })
    .unwrap();
    Post {
        shop,
        order,
        clerk,
        connection,
        token,
    }
}

pub fn post() -> Post {
    post_in(Db::for_tests(builder().build().unwrap(), Clock::fixed(at(0))).unwrap())
}

fn at(secs: i64) -> DateTime {
    DateTime::from_secs(NOW).unwrap().add_secs(secs).unwrap()
}

impl Post {
    pub fn send(&mut self) -> Res<i64> {
        let order = self.order;
        self.shop.db.run(&Ctx::user(self.clerk), |tx| {
            tx.add_message("shop.order", order, &letter(Way::Out))
        })
    }

    /// As the connector, after its token was looked at.
    pub fn come<T, F: FnOnce(&mut Tx, i64) -> Res<T>>(&mut self, work: F) -> Res<T> {
        let (connection, token) = (self.connection, self.token.clone());
        let ctx = self.shop.run(|tx| tx.connected(connection, &token))?;
        let ctx = ctx.ok_or_else(|| Error::Access("no token".to_string()))?;
        self.shop.db.run(&ctx, |tx| work(tx, connection))
    }

    pub fn take(&mut self) -> Vec<Parcel> {
        self.come(|tx, it| tx.take_messages(it, 10)).unwrap()
    }

    pub fn end(&mut self, parcel: &Parcel, end: End) -> bool {
        self.come(|tx, it| {
            let which = (parcel.no, parcel.mark.as_str(), parcel.attempt);
            tx.end_parcel(it, which, end, "까닭")
        })
        .unwrap()
    }

    pub fn settle(&mut self, message: i64, how: Settle) -> Res<()> {
        let order = self.order;
        self.shop.db.run(&Ctx::user(self.clerk), |tx| {
            tx.settle_message("shop.order", order, message, how)
        })
    }

    pub fn state(&mut self) -> State {
        let order = self.order;
        let found = self.shop.run(|tx| tx.messages("shop.order", order, 1));
        found.unwrap()[0].sending.clone().unwrap().state
    }

    pub fn bring(&mut self, key: &str, parts: &str) -> Res<Received> {
        let parts = Json::parse(parts)?;
        self.come(|tx, it| tx.receive(it, "shop.wish", key, &parts))
    }

    pub fn count(&mut self, model: &str) -> usize {
        self.shop.run(|tx| tx.count(model, Domain::All)).unwrap()
    }

    /// The clock of a database stands still in tests, so time passes by moving what has a time.
    pub fn wait(&mut self, minutes: i64) {
        self.shop
            .run(|tx| {
                for no in tx.search("mail.outbox", Domain::All)? {
                    for name in ["taken", "not_before"] {
                        if let Some(then) = tx.datetime("mail.outbox", no, name)? {
                            let then = then.add_secs(minutes.saturating_mul(-60))?;
                            tx.set("mail.outbox", no, name, then)?;
                        }
                    }
                }
                Ok(())
            })
            .unwrap();
    }
}

pub const WISH: &str = r#"{"sender":"kim@example.com","subject":"녹차","body":"열 상자"}"#;

#[test]
fn a_letter_goes_once() {
    let mut post = post();
    post.send().unwrap();
    assert_eq!(post.state(), State::Waiting);
    let parcels = post.take();
    assert_eq!(parcels.len(), 1);
    let parcel = parcels[0].clone();
    assert_eq!((parcel.id, parcel.attempt), (post.order, 1));
    assert_eq!(parcel.letter, letter(Way::Out));
    assert_eq!(parcel.until, at(300));
    assert_eq!(post.state(), State::Taken);
    assert_eq!(post.take(), []);
    // The answer may get lost any number of times.
    for _ in 0..3 {
        assert!(post.end(&parcel, End::Sent));
        assert_eq!(post.state(), State::Sent);
    }
    assert!(!post.end(&parcel, End::Failed), "it has gone");
    post.wait(10_000);
    assert_eq!(post.take(), []);
}

#[test]
fn what_certainly_did_not_go_is_tried_again_and_given_up() {
    let mut post = post();
    post.send().unwrap();
    for attempt in 1..=10 {
        let parcels = post.take();
        assert_eq!(parcels[0].attempt, attempt);
        assert!(post.end(&parcels[0], End::Failed));
        assert_eq!(post.take(), [], "not at once");
        post.wait(attempt * attempt);
        // Said twice, it doesn't start the waiting again.
        assert!(post.end(&parcels[0], End::Failed));
    }
    assert_eq!(post.state(), State::Failed);
    post.wait(10_000);
    assert_eq!(post.take(), []);
}

#[test]
fn what_can_never_go_is_given_up_at_once() {
    let mut post = post();
    let message = post.send().unwrap();
    let first = post.take()[0].clone();
    for _ in 0..2 {
        assert!(post.end(&first, End::Hopeless));
        assert_eq!(post.state(), State::Failed);
    }
    post.wait(10_000);
    assert_eq!(post.take(), []);
    // A person may have put right what was wrong outside.
    post.settle(message, Settle::Again).unwrap();
    let second = post.take()[0].clone();
    assert_eq!((second.no, second.attempt), (first.no, 2));
    assert!(post.end(&second, End::Sent));
    assert!(!post.end(&second, End::Hopeless), "it has gone");
    assert_eq!(post.state(), State::Sent);
}

#[test]
fn what_may_have_gone_waits_for_a_person() {
    let mut post = post();
    let message = post.send().unwrap();
    assert!(refused(post.settle(message, Settle::Again)).starts_with("invalid:"));
    let first = post.take()[0].clone();
    // Nothing is heard of it any more.
    post.wait(5);
    assert_eq!(post.state(), State::Unsure);
    assert_eq!(post.take(), []);
    assert_eq!(post.state(), State::Unsure);
    let order = post.order;
    let by_itself = post
        .shop
        .run(|tx| tx.settle_message("shop.order", order, message, Settle::Again));
    assert!(refused(by_itself).starts_with("bug:"), "only a person");
    post.settle(message, Settle::Again).unwrap();
    // The connector comes back and knows better. Then it doesn't go again.
    assert!(post.end(&first, End::Sent));
    assert_eq!((post.state(), post.take()), (State::Sent, vec![]));

    let message = post.send().unwrap();
    let first = post.take()[0].clone();
    assert!(post.end(&first, End::Unsure));
    post.settle(message, Settle::Again).unwrap();
    let second = post.take()[0].clone();
    assert_eq!((second.no, second.attempt), (first.no, 2));
    assert!(!post.end(&first, End::Failed), "that try is over");
    assert!(post.end(&second, End::Unsure));
    post.settle(message, Settle::Sent).unwrap();
    assert_eq!((post.state(), post.take()), (State::Sent, vec![]));
}

/// Between writing and carrying it away, rights may go.
#[test]
fn whoever_lost_the_right_sends_nothing_any_more() {
    type Loss = (&'static str, fn(&mut Post));
    let losses: [Loss; 4] = [
        ("group", |post| {
            let clerk = post.clerk;
            post.shop
                .run(|tx| {
                    let groups = tx.search("res.groups", field("code").eq("shop.clerk"))?;
                    tx.write("res.users", &[clerk], vals! { "group_ids" => groups })
                })
                .unwrap();
        }),
        ("account", |post| {
            let clerk = post.clerk;
            post.shop
                .run(|tx| tx.set("res.users", clerk, "active", false))
                .unwrap();
        }),
        ("company", |post| {
            let clerk = post.clerk;
            post.shop
                .run(|tx| {
                    let other = tx.create("res.company", vals! { "name" => "다른 회사" })?;
                    let vals = vals! { "company_id" => other, "company_ids" => vec![other] };
                    tx.write("res.users", &[clerk], vals)
                })
                .unwrap();
        }),
        ("document", |post| {
            let order = post.order;
            post.shop
                .run(|tx| {
                    let other = tx.create("res.company", vals! { "name" => "다른 회사" })?;
                    tx.set("shop.order", order, "company_id", other)
                })
                .unwrap();
        }),
    ];
    for (what, lose) in losses {
        let mut post = post();
        post.send().unwrap();
        lose(&mut post);
        assert_eq!(post.take(), [], "{what}");
        assert_eq!(post.state(), State::Refused, "{what}");
    }
}

#[test]
fn a_connection_does_only_what_it_is_allowed_to() {
    let mut post = post();
    post.send().unwrap();
    let mut others = |company: Option<i64>, tasks: Vec<i64>| {
        let (connection, token) = connect_for(&mut post.shop, company, tasks);
        let ctx = post
            .shop
            .run(|tx| tx.connected(connection, &token))
            .unwrap()
            .unwrap();
        let wish = Json::parse(WISH).unwrap();
        let taken = post
            .shop
            .db
            .run(&ctx, |tx| tx.take_messages(connection, 10))
            .unwrap();
        let brought = post
            .shop
            .db
            .run(&ctx, |tx| tx.receive(connection, "shop.wish", "1", &wish));
        // Nor does it speak for another connection.
        let foreign = post
            .shop
            .db
            .run(&ctx, |tx| tx.take_messages(post.connection, 10));
        assert!(refused(foreign).starts_with("access:"));
        (taken.len(), refused(brought))
    };
    assert_eq!(others(None, vec![]).0, 0);
    assert!(others(None, vec![]).1.starts_with("access:"));
    let other = post
        .shop
        .run(|tx| tx.create("res.company", vals! { "name" => "다른 회사" }))
        .unwrap();
    let tasks = post
        .shop
        .run(|tx| tx.search("ir.task", field("name").ne("draft/text")));
    let mut others = |company, tasks: Vec<i64>| {
        let (connection, token) = connect_for(&mut post.shop, company, tasks);
        let ctx = post
            .shop
            .run(|tx| tx.connected(connection, &token))
            .unwrap()
            .unwrap();
        post.shop
            .db
            .run(&ctx, |tx| tx.take_messages(connection, 10))
            .unwrap()
            .len()
    };
    assert_eq!(others(Some(other), tasks.unwrap()), 0, "another company");
    assert_eq!(post.take().len(), 1);
}

#[test]
fn a_token_opens_one_connection_until_it_is_dropped() {
    let mut post = post();
    let (id, token) = (post.connection, post.token.clone());
    assert_eq!(claimed_connection(&token), Some(id));
    let opens = |post: &mut Post, token: &str| {
        let found = post.shop.run(|tx| tx.connected(id, token));
        found.unwrap().is_some()
    };
    assert!(opens(&mut post, &token));
    let mut wrong = token.clone();
    wrong.pop();
    assert!(!opens(&mut post, &wrong) && !opens(&mut post, ""));
    post.shop
        .run(|tx| tx.set("ir.connection", id, "active", false))
        .unwrap();
    assert!(!opens(&mut post, &token));
    post.shop
        .run(|tx| {
            tx.set("ir.connection", id, "active", true)?;
            tx.drop_token(id)
        })
        .unwrap();
    assert!(!opens(&mut post, &token));
    // With nobody to carry it, a letter is refused at once instead of waiting forever.
    assert!(refused(post.send()).contains("연결이 없습니다"));
    for text in ["", "madang_1_ab", "madang_cx_ab", "madang_c7"] {
        assert_eq!(claimed_connection(text), None, "{text}");
    }
}

#[test]
fn an_administrator_learns_that_letters_are_stuck_and_nothing_else() {
    let mut post = post();
    let admin = post.shop.user("admin", &["base.system"]).unwrap();
    let stuck = |post: &mut Post| {
        post.shop
            .db
            .run(&Ctx::admin(admin), |tx| tx.stuck_messages())
    };
    post.send().unwrap();
    assert_eq!(stuck(&mut post).unwrap(), (0, 0));
    post.shop
        .run(|tx| {
            let message = tx.search("mail.message", Domain::All)?;
            tx.write("mail.message", &message, vals! { "date" => at(-600) })
        })
        .unwrap();
    assert_eq!(stuck(&mut post).unwrap(), (1, 0));
    post.take();
    assert_eq!(stuck(&mut post).unwrap(), (0, 0));
    post.wait(5);
    assert_eq!(stuck(&mut post).unwrap(), (0, 1));
    let clerk = Ctx::user(post.clerk);
    let other = post.shop.db.run(&clerk, |tx| tx.stuck_messages());
    assert!(refused(other).starts_with("access:"));
}

#[test]
fn nobody_logs_in_as_a_connection() {
    let mut post = post();
    let connection = post.connection;
    let result = post.shop.run(|tx| {
        let account = tx.link("ir.connection", connection, "user_id")?.unwrap();
        tx.set("res.users", account, "password", "x")
    });
    assert!(refused(result).contains("비밀번호를 정하지"));
}

#[test]
fn what_comes_twice_counts_once() {
    let mut post = post();
    let first = post.bring("m1", WISH).unwrap();
    let Received::Done { id, .. } = first else {
        panic!("{first:?}");
    };
    // The same in another order, and with what is empty anyway.
    let same = r#"{"body":"열 상자","count":null,"subject":"녹차","sender":"kim@example.com"}"#;
    for parts in [WISH, same] {
        assert_eq!(post.bring("m1", parts).unwrap(), first);
    }
    let other = WISH.replace("열 상자", "백 상자");
    assert_eq!(post.bring("m1", &other).unwrap(), Received::Different);
    assert_eq!((post.count("shop.order"), post.count("mail.inbox")), (2, 1));
    let found = post
        .shop
        .run(|tx| tx.messages("shop.order", id, 9))
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].letter.way, &found[0].sending), (Way::In, &None));
    assert_eq!(found[0].user, "우체국");
    assert_ne!(post.bring("m2", &other).unwrap(), first);
}

#[test]
fn what_can_not_be_taken_leaves_nothing() {
    let mut post = post();
    for (key, parts, part) in [
        ("m1", r#"{"sender":"who@example.com"}"#, "모르는 주소"),
        ("m1", r#"{"subject":"x"}"#, "sender"),
        ("m1", r#"{"sender":"kim@example.com\nBcc: x"}"#, "sender"),
        ("m1", r#"{"sender":"kim@example.com","count":"3"}"#, "count"),
        ("m1", r#"{"sender":"kim@example.com","uid":1}"#, "uid"),
        ("", WISH, "key"),
        ("m\n1", WISH, "key"),
    ] {
        let text = refused(post.bring(key, parts));
        assert!(
            text.starts_with("invalid:") && text.contains(part),
            "{text}"
        );
    }
    // An answer by itself could go round forever.
    let by_itself = WISH.replace("열 상자", "저절로 답하기");
    assert!(refused(post.bring("m1", &by_itself)).starts_with("bug:"));
    assert_eq!((post.count("shop.order"), post.count("mail.inbox")), (1, 0));
    assert_eq!(post.count("mail.message"), 0);
    // And so the same key still works.
    assert!(post.bring("m1", WISH).is_ok());
}

#[test]
fn the_account_of_a_connection_has_no_rights_of_its_own() {
    let mut post = post();
    let connection = post.connection;
    post.shop
        .run(|tx| {
            let account = tx.link("ir.connection", connection, "user_id")?.unwrap();
            let groups = tx.search("res.groups", field("code").eq("base.user"))?;
            tx.write("res.users", &[account], vals! { "group_ids" => groups })
        })
        .unwrap();
    assert!(refused(post.bring("m1", WISH)).starts_with("access:"));
    assert_eq!(post.count("shop.order"), 1);
}

#[test]
fn boxes_are_closed_to_everybody() {
    let mut post = post();
    post.send().unwrap();
    post.bring("m1", WISH).unwrap();
    let admin = post.shop.user("admin", &["base.system"]).unwrap();
    for who in [Ctx::user(post.clerk), Ctx::admin(admin)] {
        for model in ["mail.inbox", "mail.outbox"] {
            let read = post.shop.db.run(&who, |tx| tx.search(model, Domain::All));
            let text = refused(read);
            assert!(text.starts_with("access:") && !text.contains(SECRET));
        }
        let hash = post.shop.db.run(&who, |tx| {
            tx.text("ir.connection", post.connection, "token_hash")
        });
        assert!(refused(hash).starts_with("access:"));
    }
}

/// Wherever the power goes: the work and its letter are both there or both not, and so is what came in with its key.
#[test]
fn a_cut_leaves_both_or_nothing() {
    let folder = Folder::new("post");
    let mut post = post_in(folder.open(builder()).unwrap());
    let start = folder.len("wal");
    let (order, clerk) = (post.order, post.clerk);
    post.shop
        .db
        .run(&Ctx::user(clerk), |tx| {
            tx.set("shop.order", order, "note", "보냄")?;
            tx.add_message("shop.order", order, &letter(Way::Out))
        })
        .unwrap();
    let sent = folder.len("wal");
    post.bring("m1", WISH).unwrap();
    let (snapshot, wal) = folder.bytes();
    drop(post);
    let mut seen = Vec::new();
    for end in (start..=wal.len())
        .step_by(3)
        .chain([sent - 1, sent, wal.len()])
    {
        folder.put(&snapshot, &wal[..end]);
        let mut db = folder.open(builder()).unwrap();
        let found = db
            .run(&Ctx::system(), |tx| {
                Ok((
                    tx.text("shop.order", order, "note")? == "보냄",
                    tx.count("mail.outbox", Domain::All)?,
                    tx.count("shop.order", Domain::All)?,
                    tx.count("mail.inbox", Domain::All)?,
                ))
            })
            .unwrap();
        let wanted = if end < sent {
            (false, 0, 1, 0)
        } else if end < wal.len() {
            (true, 1, 1, 0)
        } else {
            (true, 1, 2, 1)
        };
        assert_eq!(found, wanted, "cut at {end}");
        seen.push(found);
    }
    seen.dedup();
    assert!(seen.len() >= 3);
}

/// What a module took with it isn't allowed any more when it comes back.
#[test]
fn tasks_follow_the_modules() {
    let folder = Folder::either("tasks");
    let connection = post_in(folder.open(builder()).unwrap()).connection;
    let tasks = |b: Builder| {
        let mut db = folder.open(b).unwrap();
        db.run(&Ctx::system(), |tx| {
            let mut names = Vec::new();
            for task in tx.links("ir.connection", connection, "task_ids")? {
                names.push(tx.text("ir.task", task, "name")?);
            }
            Ok((names, tx.count("ir.task", Domain::All)?))
        })
        .unwrap()
    };
    let kept = [
        "receive/mail.reply".to_string(),
        "send/mail.news".to_string(),
        "send/shop.order".to_string(),
        "send/shop.partner".to_string(),
    ];
    let (all, count) = tasks(builder());
    assert_eq!((all.len(), count), (5, 6));
    assert_eq!(tasks(declared()), (kept.to_vec(), 5));
    assert_eq!(tasks(builder()), (kept.to_vec(), 6));
}

/// The same with the way to PostgreSQL, and what the caller wasn't told is asked for again.
#[test]
#[ignore = "needs PostgreSQL"]
fn a_broken_way_to_postgres_leaves_both_or_nothing() {
    let mut base = Base::new().unwrap();
    let relay = Relay::new(base.place.address);
    let place = PostgresPlace {
        address: relay.address,
        patience_secs: 3,
        ..base.place.clone()
    };
    let db = Db::open_in_postgres(place, builder().build().unwrap(), clock()).unwrap();
    let mut post = post_in(db);
    let mut there = |table: &str| -> usize {
        let sql = format!("select count(*) from madang.\"{table}\"");
        let rows = base.client.simple(&sql).unwrap();
        rows[0][0].as_ref().unwrap().parse().unwrap()
    };
    let clerk = post.clerk;
    let partner = post
        .shop
        .run(|tx| tx.find("shop.partner", field("email").eq("kim@example.com")))
        .unwrap()
        .unwrap();
    let sent = |relay: &Relay| relay.rules.sent.load(Ordering::SeqCst);
    let write = |post: &mut Post| {
        post.shop.db.run(&Ctx::user(clerk), |tx| {
            let order = tx.create("shop.order", vals! { "partner_id" => partner })?;
            tx.add_message("shop.order", order, &letter(Way::Out))
        })
    };
    let before = sent(&relay);
    write(&mut post).unwrap();
    let middle = sent(&relay);
    post.bring("m", WISH).unwrap();
    let lengths = [middle - before, sent(&relay) - middle];
    let points = |length: i64| (1..length - 40).step_by(151).chain(length - 40..=length);
    let (mut lost, mut tries) = (0, 0);
    for point in points(lengths[0]) {
        relay.rules.left.store(point, Ordering::SeqCst);
        lost += usize::from(write(&mut post).is_err());
        relay.rules.left.store(ALL, Ordering::SeqCst);
        tries += 1;
        // One order was there before, and one has come in.
        assert_eq!(there("mail.outbox") + 2, there("shop.order"), "{point}");
        assert_eq!(there("mail.outbox"), 1 + tries - lost);
    }
    assert!(lost > 5 && lost < tries, "{lost} of {tries}");
    let old = there("shop.order");
    let mut lost = 0;
    for (at, point) in points(lengths[1]).enumerate() {
        let key = format!("m{at}");
        relay.rules.left.store(point, Ordering::SeqCst);
        lost += usize::from(post.bring(&key, WISH).is_err());
        relay.rules.left.store(ALL, Ordering::SeqCst);
        assert_eq!(
            there("shop.order") - old + 1,
            there("mail.inbox"),
            "{point}"
        );
        post.bring(&key, WISH).unwrap();
        assert_eq!(there("shop.order"), old + at + 1, "{point}");
    }
    assert!(lost > 5, "{lost}");
    post.shop.db.compare().unwrap();
}
