//! What is said with people outside, and who hears of it.

use crate::shop::{Shop, builder, clock, fill, open, refused};
use mbase::Res;
use mkernel::*;
use std::path::Path;

pub const SECRET: &str = "특별 할인";

/// Clerks sell, but only the front desk talks to people outside: `shop.ear` reads and `shop.mouth` also writes.
pub fn declared() -> Builder {
    let mut b = builder().unwrap();
    b.group("shop.ear", "읽는 사람", &["shop.clerk"]);
    b.group("shop.mouth", "보내는 사람", &["shop.ear"]);
    for model in ["shop.order", "shop.partner"] {
        b.extend(model)
            .talks_for(&["shop.ear"], &["shop.mouth"])
            .done()
            .unwrap();
    }
    b
}

pub fn letter(way: Way) -> Letter {
    Letter {
        way,
        other: "kim@example.com".to_string(),
        subject: format!("{SECRET} 제목"),
        body: format!("{SECRET} 본문\n둘째 줄"),
    }
}

fn say(shop: &mut Shop, who: &Ctx, model: &str, id: i64) -> Res<i64> {
    shop.db
        .run(who, |tx| tx.add_message(model, id, &letter(Way::Out)))
}

fn heard(shop: &mut Shop, who: &Ctx, model: &str, id: i64) -> Res<Vec<Message>> {
    shop.db.run(who, |tx| tx.messages(model, id, 10))
}

/// A connection that may do all that is declared, and its token.
pub fn connect(shop: &mut Shop, company: Option<i64>) -> (i64, String) {
    let tasks = shop
        .run(|tx| tx.search("ir.task", field("name").ne("draft/text")))
        .unwrap();
    connect_for(shop, company, tasks)
}

pub fn connect_for(shop: &mut Shop, company: Option<i64>, tasks: Vec<i64>) -> (i64, String) {
    shop.run(|tx| {
        let mut vals = vals! { "name" => "우체국", "task_ids" => tasks };
        if let Some(company) = company {
            vals.put("company_id", company);
        }
        let id = tx.create("ir.connection", vals)?;
        Ok((id, tx.new_token(id)?))
    })
    .unwrap()
}

struct Desk {
    shop: Shop,
    order: i64,
    ear: Ctx,
    mouth: Ctx,
    clerk: Ctx,
    guest: Ctx,
    /// Has every group, but works in another company.
    stranger: Ctx,
}

fn desk() -> Desk {
    let mut shop = open(declared()).unwrap();
    let tea = shop.tea;
    let order = shop.order(&[(tea, 1)]).unwrap();
    let mut user = |login: &str, group: &str| Ctx::user(shop.user(login, &[group]).unwrap());
    let (ear, mouth) = (user("ear", "shop.ear"), user("mouth", "shop.mouth"));
    let (clerk, guest) = (user("clerk", "shop.clerk"), user("guest", "base.user"));
    let far = shop.user("far", &["shop.mouth", "shop.manager"]).unwrap();
    let other = shop
        .run(|tx| {
            let other = tx.create("res.company", vals! { "name" => "다른 회사" })?;
            let vals = vals! { "company_id" => other, "company_ids" => vec![other] };
            tx.write("res.users", &[far], vals)?;
            Ok(other)
        })
        .unwrap();
    connect(&mut shop, None);
    connect(&mut shop, Some(other));
    Desk {
        shop,
        order,
        ear,
        mouth,
        clerk,
        guest,
        stranger: Ctx::user(far),
    }
}

#[test]
fn only_those_who_may_read_both_hear_of_it() {
    let mut desk = desk();
    let order = desk.order;
    let shop = &mut desk.shop;
    let id = say(shop, &desk.mouth, "shop.order", order).unwrap();
    for who in [&desk.ear, &desk.mouth] {
        let found = heard(shop, who, "shop.order", order).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].id, found[0].user.as_str()), (id, "mouth"));
        assert_eq!(found[0].letter, letter(Way::Out));
        assert!(found[0].at.is_some());
    }
    for who in [&desk.clerk, &desk.guest, &desk.stranger] {
        let text = refused(heard(shop, who, "shop.order", order));
        assert!(text.starts_with("access:") && !text.contains(SECRET));
        assert!(refused(say(shop, who, "shop.order", order)).starts_with("access:"));
    }
    assert!(refused(say(shop, &desk.ear, "shop.order", order)).starts_with("access:"));
    let told = |shop: &mut Shop, who: &Ctx| {
        shop.db
            .run(who, |tx| {
                Ok((
                    tx.may_see_messages("shop.order")?,
                    tx.may_send_messages("shop.order")?,
                    tx.may_see_messages("shop.tag")?,
                ))
            })
            .unwrap()
    };
    assert_eq!(told(shop, &desk.clerk), (false, false, false));
    assert_eq!(told(shop, &desk.ear), (true, false, false));
    assert_eq!(told(shop, &desk.mouth), (true, true, false));
    // Another model has nobody to talk to.
    assert!(refused(shop.run(|tx| tx.messages("shop.tag", 1, 1))).starts_with("bug:"));
}

/// A partner without a company belongs to all of them, but what one of them says to it doesn't.
#[test]
fn companies_that_share_a_record_do_not_share_what_is_said() {
    let mut desk = desk();
    let kim = desk.shop.kim;
    let shop = &mut desk.shop;
    say(shop, &desk.mouth, "shop.partner", kim).unwrap();
    assert_eq!(
        heard(shop, &desk.stranger, "shop.partner", kim).unwrap(),
        []
    );
    say(shop, &desk.stranger, "shop.partner", kim).unwrap();
    for who in [&desk.ear, &desk.stranger] {
        assert_eq!(heard(shop, who, "shop.partner", kim).unwrap().len(), 1);
    }
    // An order that moves to the other company leaves behind what was said for the first one.
    say(shop, &desk.mouth, "shop.order", desk.order).unwrap();
    shop.run(|tx| {
        let other = tx.find("res.company", field("name").eq("다른 회사"))?;
        tx.set("shop.order", desk.order, "company_id", other)
    })
    .unwrap();
    assert_eq!(
        heard(shop, &desk.stranger, "shop.order", desk.order).unwrap(),
        []
    );
}

/// Everybody may read this record of one company, but nobody else speaks for that company or hears of it.
#[test]
fn who_reads_a_record_of_another_company_does_not_speak_for_it() {
    let mut b = declared();
    b.model("shop.notice", "공지")
        .field("company_id", many2one("회사", "res.company"))
        .permit("base.user", "r", Domain::All)
        .talks_for(&["shop.ear"], &["shop.mouth"])
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let mouth = Ctx::user(shop.user("mouth", &["shop.mouth"]).unwrap());
    let id = shop
        .run(|tx| {
            let other = tx.create("res.company", vals! { "name" => "다른 회사" })?;
            let id = tx.create("shop.notice", vals! { "company_id" => other })?;
            tx.add_message("shop.notice", id, &letter(Way::In))?;
            Ok(id)
        })
        .unwrap();
    assert_eq!(heard(&mut shop, &mouth, "shop.notice", id).unwrap(), []);
    assert!(refused(say(&mut shop, &mouth, "shop.notice", id)).starts_with("access:"));
}

/// No way around `Tx::messages`, not even for an administrator or for somebody who may read them there.
#[test]
fn nobody_reaches_the_records_themselves() {
    let mut desk = desk();
    let shop = &mut desk.shop;
    let id = say(shop, &desk.mouth, "shop.order", desk.order).unwrap();
    let admin = Ctx::admin(shop.user("admin", &["base.system"]).unwrap());
    let model = "mail.message";
    for who in [&desk.mouth, &desk.stranger, &admin] {
        let mut tries: Vec<String> = Vec::new();
        shop.db
            .run(who, |tx| {
                for access in [Access::Create, Access::Read, Access::Update, Access::Delete] {
                    assert!(!tx.may(model, access)? && !tx.may_record(model, id, access)?);
                }
                assert!(!tx.name_of(model, id)?.contains(SECRET));
                tries.push(refused(tx.text(model, id, "subject")));
                tries.push(refused(tx.search(model, Domain::All)));
                tries.push(refused(tx.count(model, field("body").contains(SECRET))));
                tries.push(refused(tx.attempt(|tx| tx.delete(model, &[id]))));
                tries.push(refused(tx.attempt(|tx| tx.set(model, id, "body", "x"))));
                tries.push(refused(tx.attempt(|tx| tx.create(model, vals! {}))));
                Ok(())
            })
            .unwrap();
        for text in tries {
            assert!(!text.contains(SECRET), "{text}");
            assert!(text.starts_with("access:"), "{text}");
        }
    }
    let rule = |tx: &mut Tx| {
        let group = tx.find("res.groups", field("code").eq("base.user"))?;
        let vals =
            vals! { "key" => "x", "model" => model, "group_id" => group, "can_read" => true };
        tx.create("ir.access", vals)
    };
    assert!(refused(shop.db.run(&admin, rule)).contains("여기서 줄 수 없습니다"));
}

#[test]
fn no_declaration_opens_them() {
    let problems = |change: fn(&mut Builder)| {
        let mut b = declared();
        change(&mut b);
        refused(b.build())
    };
    let opened = problems(|b| {
        let all = b
            .extend("mail.message")
            .permit("base.user", "r", Domain::All);
        all.done().unwrap();
    });
    assert!(opened.contains("닫힌 모델에는"), "{opened}");
    let linked = problems(|b| {
        b.extend("shop.order")
            .field("last_id", many2one("마지막", "mail.message"))
            .done()
            .unwrap();
    });
    assert!(linked.contains("닫힌 모델이라"), "{linked}");
    let unknown = problems(|b| {
        let nobody = b.extend("shop.order").talks_for(&["shop.none"], &[]);
        nobody.done().unwrap();
    });
    assert!(unknown.contains("shop.none 그룹이 없습니다"), "{unknown}");
}

#[test]
fn notes_stay_inside_and_letters_out_of_the_history() {
    let mut desk = desk();
    let order = desk.order;
    let shop = &mut desk.shop;
    shop.db
        .run(&desk.mouth, |tx| {
            tx.post("shop.order", order, "값을 더 깎지 말 것")?;
            tx.set("shop.order", order, "state", "open")
        })
        .unwrap();
    shop.run(|tx| {
        assert_eq!(tx.count("mail.message", Domain::All)?, 0);
        assert_eq!(tx.messages("shop.order", order, 10)?, []);
        Ok(())
    })
    .unwrap();
    say(shop, &desk.mouth, "shop.order", order).unwrap();
    // A clerk reads the history, and nothing of the message is in it.
    let history = shop
        .db
        .run(&desk.clerk, |tx| tx.history("shop.order", order))
        .unwrap();
    assert!(!format!("{history:?}").contains(SECRET));
    assert_eq!(history.len(), 3);
}

#[test]
fn only_a_connection_says_what_came_from_outside() {
    let mut desk = desk();
    let order = desk.order;
    let shop = &mut desk.shop;
    let forged = shop.db.run(&desk.mouth, |tx| {
        tx.add_message("shop.order", order, &letter(Way::In))
    });
    assert!(refused(forged).starts_with("access:"));
    shop.run(|tx| tx.add_message("shop.order", order, &letter(Way::In)))
        .unwrap();
    let found = heard(shop, &desk.ear, "shop.order", order).unwrap();
    assert_eq!(found[0].letter, letter(Way::In));
}

#[test]
fn a_letter_has_one_line_each_and_an_end() {
    let mut desk = desk();
    let order = desk.order;
    let mut send = |change: fn(&mut Letter)| {
        let mut one = letter(Way::Out);
        change(&mut one);
        let sent = desk
            .shop
            .db
            .run(&desk.mouth, |tx| tx.add_message("shop.order", order, &one));
        refused(sent)
    };
    assert!(send(|it| it.other = " ".to_string()).starts_with("invalid:"));
    assert!(send(|it| it.other.push_str("\r\nBcc: all@example.com")).starts_with("invalid:"));
    assert!(send(|it| it.subject.push('\n')).starts_with("invalid:"));
    assert!(send(|it| it.subject = "가".repeat(999)).starts_with("invalid:"));
    assert!(send(|it| it.body = "x".repeat(65_537)).starts_with("invalid:"));
    assert!(send(|it| it.body.push('\0')).starts_with("invalid:"));
    assert_eq!(send(|it| it.body = "x".repeat(65_536)), "it worked");
}

#[test]
fn they_go_with_their_record_only() {
    let mut desk = desk();
    let (order, kim) = (desk.order, desk.shop.kim);
    let shop = &mut desk.shop;
    say(shop, &desk.mouth, "shop.order", order).unwrap();
    say(shop, &desk.mouth, "shop.partner", kim).unwrap();
    shop.run(|tx| tx.delete("shop.order", &[order])).unwrap();
    shop.run(|tx| {
        assert_eq!(tx.count("mail.message", Domain::All)?, 1);
        assert_eq!(tx.messages("shop.partner", kim, 10)?.len(), 1);
        Ok(())
    })
    .unwrap();
}

/// `cargo test --release -p mkernel a_hundred_thousand -- --ignored --nocapture`, first with `MAKE=1` and then without, so
/// that the second one tells what a start takes. `/usr/bin/time -l` tells the memory.
#[test]
#[ignore = "measures, checks little"]
fn a_hundred_thousand_messages() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("mkernel-messages");
    let number = |name: &str, usual: usize| {
        std::env::var(name).map_or(usual, |value| value.parse().unwrap())
    };
    let (count, letters) = (number("COUNT", 100_000), number("LETTERS", 500));
    let is_new = std::env::var("MAKE").is_ok();
    if is_new {
        let _ = std::fs::remove_dir_all(&dir);
    }
    let now = mbase::platform::now_millis;
    let start = now();
    let mut db = Db::open(&dir, declared().build().unwrap(), clock()).unwrap();
    println!("open: {} ms", now().saturating_sub(start));
    if is_new {
        let mut shop = fill(db).unwrap();
        let (kim, start) = (shop.kim, now());
        for _ in 0..count.div_euclid(1_000) {
            shop.run(|tx| {
                for place in 0..1_000 {
                    let one = Letter {
                        body: format!("{place} {}", "가".repeat(letters)),
                        ..letter(Way::In)
                    };
                    tx.add_message("shop.partner", kim, &one)?;
                }
                Ok(())
            })
            .unwrap();
        }
        println!("write {count}: {} ms", now().saturating_sub(start));
        return;
    }
    let start = now();
    let found = db
        .run(&Ctx::system(), |tx| {
            assert_eq!(tx.count("mail.message", Domain::All)?, count);
            let kim = tx
                .find("shop.partner", field("name").eq("김가네"))?
                .unwrap();
            tx.messages("shop.partner", kim, 50)
        })
        .unwrap();
    println!("read 50: {} ms", now().saturating_sub(start));
    assert_eq!(found.len(), 50);
}
