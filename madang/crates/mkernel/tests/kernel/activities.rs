//! What somebody has to do about a record: who may give it to whom, who sees it and who closes it.

use crate::shop::{Shop, day, refused};
use mbase::Res;
use mkernel::*;

const PARTNER: &str = "shop.partner";
const PRODUCT: &str = "shop.product";
const WHAT: &str = "합병 서류 받기";

struct Desk {
    shop: Shop,
    kim: i64,
    lee: i64,
    manager: i64,
}

fn desk() -> Desk {
    let mut shop = Shop::new().unwrap();
    let kim = shop.user("kim", &["shop.clerk"]).unwrap();
    let lee = shop.user("lee", &["shop.clerk"]).unwrap();
    let manager = shop.user("manager", &["shop.manager"]).unwrap();
    Desk {
        shop,
        kim,
        lee,
        manager,
    }
}

fn task(who: i64, what: &str, due: &str) -> Task {
    Task {
        user: who,
        what: what.to_string(),
        due: day(due),
    }
}

fn give(desk: &mut Desk, from: i64, model: &str, id: i64, task: &Task) -> Res<i64> {
    desk.shop
        .db
        .run(&Ctx::user(from), |tx| tx.add_activity(model, id, task))
}

fn own(desk: &mut Desk, who: i64) -> Vec<String> {
    let found = desk
        .shop
        .db
        .run(&Ctx::user(who), |tx| tx.own_activities())
        .unwrap();
    found.into_iter().map(|it| it.what).collect()
}

fn on(desk: &mut Desk, who: i64, model: &str, id: i64) -> Res<Vec<Activity>> {
    desk.shop
        .db
        .run(&Ctx::user(who), |tx| tx.activities(model, id, 5))
}

fn close(desk: &mut Desk, who: i64, id: i64, how: Close) -> Res<()> {
    desk.shop
        .db
        .run(&Ctx::user(who), |tx| tx.close_activity(id, how))
}

/// Moves the partner to a company in which nobody here works.
fn take_away(desk: &mut Desk, partner: i64) {
    desk.shop
        .run(|tx| {
            let other = tx.create("res.company", vals! { "name" => "다른 회사" })?;
            tx.set(PARTNER, partner, "company_id", other)
        })
        .unwrap();
}

#[test]
fn it_is_given_seen_and_done() {
    let mut desk = desk();
    let (kim, lee, tea) = (desk.kim, desk.lee, desk.shop.tea);
    give(
        &mut desk,
        kim,
        PRODUCT,
        tea,
        &task(lee, "나중", "2027-02-01"),
    )
    .unwrap();
    let first = give(
        &mut desk,
        kim,
        PRODUCT,
        tea,
        &task(lee, "  먼저 ", "2027-01-05"),
    )
    .unwrap();
    assert_eq!(own(&mut desk, lee), ["먼저", "나중"]);
    assert_eq!(own(&mut desk, kim), Vec::<String>::new());
    let seen = on(&mut desk, kim, PRODUCT, tea).unwrap();
    assert_eq!(
        (seen[0].user.as_str(), seen[0].author.as_str()),
        ("lee", "kim")
    );
    assert_eq!(seen[0].due, Some(day("2027-01-05")));
    assert!(!seen[0].is_own && seen[0].may_finish && seen[0].may_drop);
    close(&mut desk, lee, first, Close::Done).unwrap();
    assert_eq!(own(&mut desk, lee), ["나중"]);
    let seen = on(&mut desk, kim, PRODUCT, tea).unwrap();
    assert_eq!(seen.len(), 2);
    let closed = seen[1].closed.clone().unwrap();
    assert_eq!((closed.how, closed.user.as_str()), (Close::Done, "lee"));
    assert!(!seen[1].may_finish && !seen[1].may_drop);
    assert!(refused(close(&mut desk, lee, first, Close::Done)).contains("이미 끝난"));
}

/// Two clerks may only read a product, a manager may change it.
#[test]
fn only_those_concerned_close_it() {
    let mut desk = desk();
    let (kim, lee, manager) = (desk.kim, desk.lee, desk.manager);
    let tea = desk.shop.tea;
    let other = desk.shop.user("park", &["shop.clerk"]).unwrap();
    let given = task(lee, WHAT, "2027-01-05");
    let id = give(&mut desk, kim, PRODUCT, tea, &given).unwrap();
    for (who, how) in [
        (other, Close::Done),
        (other, Close::Dropped),
        (lee, Close::Dropped),
    ] {
        assert!(refused(close(&mut desk, who, id, how)).starts_with("access:"));
    }
    let seen = on(&mut desk, lee, PRODUCT, tea).unwrap();
    assert!(seen[0].is_own && seen[0].may_finish && !seen[0].may_drop);
    close(&mut desk, kim, id, Close::Dropped).unwrap();
    let id = give(&mut desk, kim, PRODUCT, tea, &given).unwrap();
    close(&mut desk, manager, id, Close::Dropped).unwrap();
    let seen = on(&mut desk, other, PRODUCT, tea).unwrap();
    assert!(
        seen.iter()
            .all(|it| it.closed.as_ref().unwrap().how == Close::Dropped)
    );
}

#[test]
fn nobody_gets_what_they_cannot_read() {
    let mut desk = desk();
    let (kim, lee) = (desk.kim, desk.lee);
    let (partner, tea) = (desk.shop.kim, desk.shop.tea);
    let stranger = desk.shop.user("stranger", &["base.user"]).unwrap();
    let gone = desk.shop.user("gone", &["shop.clerk"]).unwrap();
    desk.shop
        .run(|tx| tx.set("res.users", gone, "active", false))
        .unwrap();
    for who in [stranger, gone, 1, 9999] {
        let result = give(
            &mut desk,
            kim,
            PARTNER,
            partner,
            &task(who, WHAT, "2027-01-05"),
        );
        assert!(refused(result).contains("맡길 수 없습니다"), "{}", who);
    }
    let given = task(lee, WHAT, "2027-01-05");
    let result = give(&mut desk, stranger, PRODUCT, tea, &given);
    assert!(refused(result).starts_with("access:"));
    assert!(refused(give(&mut desk, kim, PRODUCT, 9999, &given)).starts_with("not found:"));
    for what in ["", " ", "두\n줄", &"가".repeat(201)] {
        let result = give(
            &mut desk,
            kim,
            PARTNER,
            partner,
            &task(lee, what, "2027-01-05"),
        );
        assert!(refused(result).contains("한 줄로"), "{what}");
    }
    assert!(give(&mut desk, kim, "ir.access", 1, &given).is_err());
    assert!(give(&mut desk, kim, "mail.message", 1, &given).is_err());
}

/// The program has given it, and then the record goes to somebody else.
#[test]
fn it_goes_with_the_right_to_the_record() {
    let mut desk = desk();
    let (kim, lee, partner) = (desk.kim, desk.lee, desk.shop.kim);
    let id = give(
        &mut desk,
        kim,
        PARTNER,
        partner,
        &task(lee, WHAT, "2027-01-05"),
    )
    .unwrap();
    assert_eq!(own(&mut desk, lee), [WHAT]);
    take_away(&mut desk, partner);
    for who in [lee, kim] {
        assert_eq!(own(&mut desk, who), Vec::<String>::new());
        assert!(!refused(on(&mut desk, who, PARTNER, partner)).contains(WHAT));
        for how in [Close::Done, Close::Dropped] {
            // The same words as for one that never was.
            let text = refused(close(&mut desk, who, id, how));
            assert_eq!(text, refused(close(&mut desk, who, 9999, how)));
        }
    }
    desk.shop
        .run(|tx| tx.set(PARTNER, partner, "company_id", Value::Null))
        .unwrap();
    assert_eq!(own(&mut desk, lee), [WHAT]);
}

#[test]
fn it_goes_with_the_record() {
    let mut desk = desk();
    let (kim, lee) = (desk.kim, desk.lee);
    let partner = desk
        .shop
        .run(|tx| tx.create(PARTNER, vals! { "name" => "박가네" }))
        .unwrap();
    give(
        &mut desk,
        kim,
        PARTNER,
        partner,
        &task(lee, WHAT, "2027-01-05"),
    )
    .unwrap();
    desk.shop.run(|tx| tx.delete(PARTNER, &[partner])).unwrap();
    let left = desk
        .shop
        .run(|tx| tx.count("mail.activity", Domain::All))
        .unwrap();
    assert_eq!((left, own(&mut desk, lee).len()), (0, 0));
}

#[test]
fn nobody_reaches_the_records_themselves() {
    let mut desk = desk();
    let (kim, lee, tea) = (desk.kim, desk.lee, desk.shop.tea);
    let id = give(&mut desk, kim, PRODUCT, tea, &task(lee, WHAT, "2027-01-05")).unwrap();
    let admin = Ctx::admin(desk.shop.user("admin", &["base.system"]).unwrap());
    let model = "mail.activity";
    for who in [&Ctx::user(kim), &Ctx::user(lee), &admin] {
        let tries = desk.shop.db.run(who, |tx| {
            assert!(!tx.name_of(model, id)?.contains(WHAT));
            Ok([
                refused(tx.text(model, id, "what")),
                refused(tx.search(model, Domain::All)),
                refused(tx.count(model, field("what").contains(WHAT))),
                refused(tx.attempt(|tx| tx.set(model, id, "user_id", 2))),
                refused(tx.attempt(|tx| tx.delete(model, &[id]))),
            ])
        });
        for text in tries.unwrap() {
            assert!(
                text.starts_with("access:") && !text.contains(WHAT),
                "{text}"
            );
        }
    }
}
