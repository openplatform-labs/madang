//! An answer finds the record that its letter was about, and stands there by itself only if it is certain who sent it.

use crate::messages::connect;
use crate::post::{Post, post};
use crate::shop::refused;
use mbase::{Json, Res};
use mkernel::*;

const HER: &str = "kim@example.com";

struct Came<'a> {
    reply: &'a str,
    sender: &'a str,
    is_verified: bool,
    is_automatic: bool,
}

fn came(reply: &str) -> Came<'_> {
    Came {
        reply,
        sender: HER,
        is_verified: true,
        is_automatic: false,
    }
}

impl Came<'_> {
    fn parts(&self) -> Json {
        Json::obj(vec![
            ("reply", Json::from(self.reply)),
            ("sender", Json::from(self.sender)),
            ("subject", Json::from("Re: 견적")),
            ("body", Json::from("좋습니다.")),
            ("is_verified", Json::from(self.is_verified)),
            ("is_automatic", Json::from(self.is_automatic)),
        ])
    }
}

fn bring(post: &mut Post, key: &str, came: &Came<'_>) -> Res<Received> {
    let parts = came.parts();
    post.come(|tx, it| tx.receive(it, "mail.reply", key, &parts))
}

/// Sends a letter, and gives the address that went with it.
fn sent(post: &mut Post) -> String {
    post.send().unwrap();
    let parcel = post.take()[0].clone();
    assert!(post.end(&parcel, End::Sent));
    parcel.reply
}

fn heard(post: &mut Post, who: i64) -> Vec<Message> {
    let order = post.order;
    let mut found = post
        .shop
        .db
        .run(&Ctx::user(who), |tx| tx.messages("shop.order", order, 200))
        .unwrap();
    found.retain(|it| it.letter.way == Way::In);
    found
}

fn decide(post: &mut Post, who: i64, message: i64, how: Decide) -> Res<()> {
    let order = post.order;
    post.shop.db.run(&Ctx::user(who), |tx| {
        tx.decide_reply("shop.order", order, message, how)
    })
}

#[test]
fn an_answer_joins_what_was_said() {
    let mut post = post();
    let reply = sent(&mut post);
    assert_eq!(reply.len(), 32);
    let order = post.order;
    for _ in 0..3 {
        let done = Received::Done {
            model: "shop.order".to_string(),
            id: order,
        };
        assert_eq!(bring(&mut post, "a", &came(&reply)).unwrap(), done);
    }
    let clerk = post.clerk;
    let found = heard(&mut post, clerk);
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].letter.other.as_str(), &found[0].held),
        (HER, &None)
    );
    let ear = post.shop.user("ear", &["shop.ear"]).unwrap();
    assert_eq!(heard(&mut post, ear).len(), 1);
    // Whoever wrote the letter hears of it without following the record, once also if they do.
    let news = |post: &mut Post| {
        let clerk = Ctx::user(post.clerk);
        post.shop.db.run(&clerk, |tx| tx.own_news()).unwrap()
    };
    assert_eq!(news(&mut post).len(), 1);
    post.shop
        .db
        .run(&Ctx::user(clerk), |tx| {
            tx.follow_record("shop.order", order, true)
        })
        .unwrap();
    bring(&mut post, "b", &came(&reply)).unwrap();
    assert_eq!(news(&mut post).len(), 2);
    // Case is lost on the way of some mails.
    let mut shouted = came(&reply);
    shouted.sender = "Kim@Example.com";
    bring(&mut post, "c", &shouted).unwrap();
    assert_eq!(heard(&mut post, clerk)[0].held, None);
}

#[test]
fn what_is_doubtful_waits_beside_for_whoever_may_send() {
    let mut post = post();
    let reply = sent(&mut post);
    let ear = post.shop.user("ear", &["shop.ear"]).unwrap();
    let (order, clerk) = (post.order, post.clerk);
    post.shop
        .db
        .run(&Ctx::user(ear), |tx| {
            tx.follow_record("shop.order", order, true)
        })
        .unwrap();
    let cases = [
        (
            Came {
                is_verified: false,
                ..came(&reply)
            },
            Doubt::Unverified,
        ),
        (
            Came {
                sender: "lee@example.com",
                ..came(&reply)
            },
            Doubt::Stranger,
        ),
        (
            Came {
                is_automatic: true,
                is_verified: false,
                ..came(&reply)
            },
            Doubt::Automatic,
        ),
    ];
    for (number, (came, doubt)) in cases.iter().enumerate() {
        bring(&mut post, &format!("d{number}"), came).unwrap();
        let found = heard(&mut post, clerk);
        let held = found[0].held.clone().unwrap();
        assert_eq!((held.doubt, held.kept_by.as_str()), (*doubt, ""));
    }
    // Others neither see it nor hear that there is something.
    assert_eq!(heard(&mut post, ear).len(), 0);
    let told = |post: &mut Post, who: i64| {
        let found = post.shop.db.run(&Ctx::user(who), |tx| tx.own_news());
        found.unwrap().len()
    };
    assert_eq!((told(&mut post, ear), told(&mut post, clerk)), (0, 3));

    let ids: Vec<i64> = heard(&mut post, clerk).iter().map(|it| it.id).collect();
    let by_reader = decide(&mut post, ear, ids[0], Decide::Keep);
    assert!(refused(by_reader).starts_with("access:"));
    decide(&mut post, clerk, ids[0], Decide::Keep).unwrap();
    decide(&mut post, clerk, ids[1], Decide::Drop).unwrap();
    for id in [ids[0], ids[1], 9999] {
        let again = decide(&mut post, clerk, id, Decide::Drop);
        assert!(refused(again).starts_with("invalid:"), "decided already");
    }
    let found = heard(&mut post, ear);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].held.clone().unwrap().kept_by, "mouth");
    assert_eq!((told(&mut post, ear), told(&mut post, clerk)), (1, 2));
    // What was dropped doesn't come back with the same key.
    bring(&mut post, "d1", &cases[1].0).unwrap();
    assert_eq!(heard(&mut post, clerk).len(), 2);
}

#[test]
fn an_unknown_address_leaves_nothing() {
    let mut post = post();
    let reply = sent(&mut post);
    let boxed = |post: &mut Post| (post.count("mail.message"), post.count("mail.inbox"));
    let before = boxed(&mut post);
    let upper = reply.to_uppercase();
    for wrong in ["0", "ffffffffffffffffffffffffffffffff", upper.as_str()] {
        let text = refused(bring(&mut post, "x", &came(wrong)));
        assert!(text.contains("모르는 답장 주소"), "{text}");
    }
    // Another company's connection, though it may receive answers.
    let other = post
        .shop
        .run(|tx| tx.create("res.company", vals! { "name" => "다른 회사" }))
        .unwrap();
    let (connection, token) = connect(&mut post.shop, Some(other));
    let far = post.shop.run(|tx| tx.connected(connection, &token));
    let parts = came(&reply).parts();
    let foreign = post.shop.db.run(&far.unwrap().unwrap(), |tx| {
        tx.receive(connection, "mail.reply", "x", &parts)
    });
    assert!(refused(foreign).contains("모르는 답장 주소"));
    assert_eq!(boxed(&mut post), before);
    // Only the hash is kept, wherever one looks.
    let kept = post.shop.run(|tx| {
        let ids = tx.search("mail.address", Domain::All)?;
        ids.iter()
            .map(|id| tx.text("mail.address", *id, "hash"))
            .collect::<Res<Vec<String>>>()
    });
    let kept = kept.unwrap();
    assert!(kept.len() == 1 && kept[0].len() == 64 && !kept[0].contains(&reply));
    // It goes with its record.
    let order = post.order;
    post.shop
        .run(|tx| tx.delete("shop.order", &[order]))
        .unwrap();
    assert_eq!(post.count("mail.address"), 0);
    assert!(refused(bring(&mut post, "y", &came(&reply))).contains("모르는"));
}

#[test]
fn every_try_has_its_address_for_a_while() {
    let mut post = post();
    let message = post.send().unwrap();
    let first = post.take()[0].clone();
    assert!(post.end(&first, End::Unsure));
    post.settle(message, Settle::Again).unwrap();
    let second = post.take()[0].clone();
    assert_ne!(first.reply, second.reply);
    // The first may have arrived after all.
    bring(&mut post, "1", &came(&first.reply)).unwrap();
    bring(&mut post, "2", &came(&second.reply)).unwrap();
    let clerk = post.clerk;
    assert!(heard(&mut post, clerk).iter().all(|it| it.held.is_none()));
    post.shop
        .run(|tx| {
            for id in tx.search("mail.address", Domain::All)? {
                let until = tx.datetime("mail.address", id, "until")?.unwrap();
                assert_eq!(until, tx.now().add_secs(180 * 86_400)?);
                tx.set("mail.address", id, "until", tx.now().add_secs(-1)?)?;
            }
            Ok(())
        })
        .unwrap();
    bring(&mut post, "3", &came(&second.reply)).unwrap();
    let held = heard(&mut post, clerk)[0].held.clone().unwrap();
    assert_eq!(held.doubt, Doubt::Late);
}

#[test]
fn nobody_fills_the_memory_with_answers() {
    let mut post = post();
    let reply = sent(&mut post);
    let forged = Came {
        is_verified: false,
        ..came(&reply)
    };
    for number in 0..20 {
        bring(&mut post, &format!("f{number}"), &forged).unwrap();
    }
    assert!(refused(bring(&mut post, "f20", &forged)).contains("너무 많"));
    // The right one still comes through.
    for number in 0..80 {
        bring(&mut post, &format!("g{number}"), &came(&reply)).unwrap();
    }
    assert!(refused(bring(&mut post, "g80", &came(&reply))).contains("너무 많"));
}
