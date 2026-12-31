//! Who follows a record hears what others do with it, as long as they may read just that.

use crate::messages::{SECRET, connect, declared, letter};
use crate::shop::{Shop, day, open, refused};
use mbase::Res;
use mkernel::*;

const PARTNER: &str = "shop.partner";

struct Desk {
    shop: Shop,
    partner: i64,
    /// May read and send letters.
    kim: i64,
    /// May neither, but works with the same records.
    lee: i64,
    manager: i64,
}

fn desk() -> Desk {
    let mut b = declared();
    b.group("shop.boss", "이력을 보는 사람", &["shop.clerk"]);
    b.extend("shop.order")
        .history_for(&["shop.boss"])
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let kim = shop.user("kim", &["shop.mouth"]).unwrap();
    let lee = shop.user("lee", &["shop.clerk"]).unwrap();
    let manager = shop.user("manager", &["shop.manager"]).unwrap();
    connect(&mut shop, None);
    Desk {
        partner: shop.kim,
        shop,
        kim,
        lee,
        manager,
    }
}

impl Desk {
    fn as_user<T, F: FnOnce(&mut Tx) -> Res<T>>(&mut self, who: i64, work: F) -> Res<T> {
        self.shop.db.run(&Ctx::user(who), work)
    }

    fn follow(&mut self, who: i64) {
        let partner = self.partner;
        self.as_user(who, |tx| tx.follow_record(PARTNER, partner, true))
            .unwrap();
    }

    fn news(&mut self, who: i64) -> Vec<Told> {
        let found = self.as_user(who, |tx| tx.own_news()).unwrap();
        found.into_iter().map(|it| it.what).collect()
    }

    fn left(&mut self, model: &str) -> usize {
        self.shop.run(|tx| tx.count(model, Domain::All)).unwrap()
    }
}

fn note(text: &str) -> Told {
    Told::Note(text.to_string())
}

#[test]
fn followers_hear_what_others_do() {
    let mut desk = desk();
    let (kim, lee, manager, partner) = (desk.kim, desk.lee, desk.manager, desk.partner);
    desk.follow(lee);
    desk.follow(lee);
    desk.follow(manager);
    let names = desk
        .as_user(kim, |tx| tx.followers(PARTNER, partner))
        .unwrap();
    assert_eq!(
        names,
        [(lee, "lee".to_string()), (manager, "manager".to_string())]
    );
    desk.as_user(kim, |tx| {
        tx.post(PARTNER, partner, "통화함")?;
        tx.set(PARTNER, partner, "name", "새 이름")
    })
    .unwrap();
    let found = desk.as_user(lee, |tx| tx.own_news()).unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(
        (found[0].author.as_str(), found[0].record),
        ("kim", partner)
    );
    let Told::Changed(changes) = &found[0].what else {
        panic!("{found:?}");
    };
    assert_eq!(changes[0].new, "새 이름");
    assert_eq!(found[1].what, note("통화함"));
    assert_eq!(desk.news(kim), []);
    // Nobody hears of their own doings.
    desk.as_user(lee, |tx| tx.post(PARTNER, partner, "나도 통화함"))
        .unwrap();
    assert_eq!(desk.news(lee).len(), 2);
    assert_eq!(desk.news(manager)[0], note("나도 통화함"));
    // Who looks at it has heard it all, and the other hasn't.
    desk.as_user(lee, |tx| tx.see_record(PARTNER, partner))
        .unwrap();
    assert_eq!((desk.news(lee).len(), desk.news(manager).len()), (0, 3));
    desk.as_user(lee, |tx| tx.follow_record(PARTNER, partner, false))
        .unwrap();
    desk.as_user(kim, |tx| tx.post(PARTNER, partner, "또 통화함"))
        .unwrap();
    assert_eq!((desk.news(lee).len(), desk.news(manager).len()), (0, 4));
}

/// What failed has not happened.
#[test]
fn nothing_is_told_of_what_was_undone() {
    let mut desk = desk();
    let (kim, lee, partner) = (desk.kim, desk.lee, desk.partner);
    desk.follow(lee);
    let failed = desk.as_user(kim, |tx| {
        tx.post(PARTNER, partner, "통화함")?;
        tx.set(PARTNER, partner, "name", "")
    });
    assert!(failed.is_err());
    assert_eq!(desk.news(lee), []);
}

#[test]
fn news_go_with_the_right_to_the_record() {
    let mut desk = desk();
    let (kim, lee, partner) = (desk.kim, desk.lee, desk.partner);
    desk.follow(lee);
    desk.as_user(kim, |tx| tx.post(PARTNER, partner, SECRET))
        .unwrap();
    let id = desk.as_user(lee, |tx| tx.own_news()).unwrap()[0].id;
    // Of somebody else's, it is as if there were none.
    let gone = refused(desk.as_user(lee, |tx| tx.see_news(9999)));
    assert_eq!(refused(desk.as_user(kim, |tx| tx.see_news(id))), gone);
    desk.shop
        .run(|tx| {
            let other = tx.create("res.company", vals! { "name" => "다른 회사" })?;
            tx.set(PARTNER, partner, "company_id", other)?;
            tx.post(PARTNER, partner, SECRET)
        })
        .unwrap();
    assert_eq!(desk.news(lee), []);
    assert_eq!(refused(desk.as_user(lee, |tx| tx.see_news(id))), gone);
    for result in [
        desk.as_user(lee, |tx| tx.follow_record(PARTNER, partner, true)),
        desk.as_user(lee, |tx| tx.follow_record(PARTNER, partner, false)),
        desk.as_user(lee, |tx| tx.followers(PARTNER, partner).map(|_| ())),
    ] {
        assert!(refused(result).starts_with("access:"));
    }
    let names = desk.shop.run(|tx| tx.followers(PARTNER, partner)).unwrap();
    assert_eq!(names, []);
    desk.shop
        .run(|tx| tx.set(PARTNER, partner, "company_id", Value::Null))
        .unwrap();
    assert!(desk.news(lee).contains(&note(SECRET)));
}

/// To follow a record opens neither a field, nor a history, nor what is said with people outside.
#[test]
fn each_reads_only_their_part() {
    let mut desk = desk();
    let (kim, lee, manager, partner) = (desk.kim, desk.lee, desk.manager, desk.partner);
    let tea = desk.shop.tea;
    let order = desk.shop.order(&[(tea, 1)]).unwrap();
    for who in [kim, lee] {
        desk.follow(who);
        desk.as_user(who, |tx| tx.follow_record("shop.order", order, true))
            .unwrap();
    }
    desk.as_user(manager, |tx| tx.set(PARTNER, partner, "limit", 777))
        .unwrap();
    desk.shop
        .run(|tx| {
            tx.post("shop.order", order, SECRET)?;
            tx.add_message(PARTNER, partner, &letter(Way::In))
        })
        .unwrap();
    assert_eq!(desk.news(lee), []);
    let found = desk.news(kim);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(matches!(&found[0], Told::Letter { subject, .. } if subject.contains(SECRET)));
    // Taken away afterwards.
    desk.shop
        .run(|tx| {
            let groups = tx.search("res.groups", field("code").eq("shop.clerk"))?;
            tx.set("res.users", kim, "group_ids", groups)
        })
        .unwrap();
    assert_eq!(desk.news(kim), []);
}

#[test]
fn those_concerned_hear_of_what_is_to_be_done() {
    let mut desk = desk();
    let (kim, lee, manager, partner) = (desk.kim, desk.lee, desk.manager, desk.partner);
    let give = |desk: &mut Desk, user: i64| {
        let task = Task {
            user,
            what: "서류 받기".to_string(),
            due: day("2027-01-05"),
        };
        desk.as_user(kim, |tx| tx.add_activity(PARTNER, partner, &task))
            .unwrap()
    };
    let what = || "서류 받기".to_string();
    let id = give(&mut desk, lee);
    assert_eq!(desk.news(lee), [Told::Given(what())]);
    desk.as_user(lee, |tx| tx.close_activity(id, Close::Done))
        .unwrap();
    assert_eq!(desk.news(lee), []);
    assert_eq!(desk.news(kim), [Told::Closed(what(), Close::Done)]);
    // The one who does it and the one who gave it hear of a third.
    let id = give(&mut desk, lee);
    desk.as_user(manager, |tx| tx.close_activity(id, Close::Dropped))
        .unwrap();
    assert_eq!(desk.news(lee), [Told::Closed(what(), Close::Dropped)]);
    assert_eq!(desk.news(kim).len(), 2);
    give(&mut desk, kim);
    assert_eq!(desk.news(kim).len(), 2);
}

#[test]
fn nothing_piles_up() {
    let mut desk = desk();
    let (kim, lee, manager, partner) = (desk.kim, desk.lee, desk.manager, desk.partner);
    desk.follow(lee);
    desk.follow(manager);
    desk.shop
        .run(|tx| tx.set("res.users", manager, "active", false))
        .unwrap();
    desk.as_user(kim, |tx| {
        for number in 0..205 {
            tx.post(PARTNER, partner, &number.to_string())?;
        }
        Ok(())
    })
    .unwrap();
    let found = desk.news(lee);
    assert_eq!((found.len(), &found[0]), (200, &note("204")));
    assert_eq!(desk.left("mail.news"), 200);
    let gone = desk
        .shop
        .run(|tx| tx.create(PARTNER, vals! { "name" => "박가네" }))
        .unwrap();
    desk.partner = gone;
    desk.follow(lee);
    desk.as_user(kim, |tx| tx.post(PARTNER, gone, "끝"))
        .unwrap();
    assert_eq!(desk.left("mail.follower"), 3);
    desk.shop.run(|tx| tx.delete(PARTNER, &[gone])).unwrap();
    assert_eq!(
        (desk.left("mail.follower"), desk.left("mail.news")),
        (2, 199)
    );
}

#[test]
fn nobody_reaches_the_records_of_it() {
    let mut desk = desk();
    let (kim, lee, partner) = (desk.kim, desk.lee, desk.partner);
    desk.follow(lee);
    desk.as_user(kim, |tx| tx.post(PARTNER, partner, SECRET))
        .unwrap();
    let admin = Ctx::admin(desk.shop.user("admin", &["base.system"]).unwrap());
    for who in [&Ctx::user(kim), &Ctx::user(lee), &admin] {
        for model in ["mail.follower", "mail.news"] {
            let tries = desk.shop.db.run(who, |tx| {
                Ok([
                    refused(tx.search(model, Domain::All)),
                    refused(tx.count(model, Domain::All)),
                    refused(tx.attempt(|tx| tx.delete(model, &[1]))),
                    refused(tx.attempt(|tx| tx.create(model, vals! { "user_id" => kim }))),
                ])
            });
            for text in tries.unwrap() {
                assert!(text.starts_with("access:"), "{text}");
            }
        }
    }
    for model in ["ir.access", "mail.news", "mail.activity"] {
        assert!(
            desk.as_user(kim, |tx| tx.follow_record(model, 1, true))
                .is_err()
        );
    }
}
