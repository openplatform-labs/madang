//! Names of records that only those hear who may read the records.

use crate::shop::{Shop, builder, line, open, refused};
use mbase::{Error, Res};
use mkernel::*;

const HIDDEN: &str = "비공개";

/// Partners named 김가네 are hidden from everybody, and so is their name. Orders keep it in a text of their own.
fn shop() -> Shop {
    let mut b = builder().unwrap();
    b.extend("shop.partner")
        .restrict("r", field("name").ne("김가네"))
        .private_names()
        .done()
        .unwrap();
    b.extend("shop.order")
        .field(
            "summary",
            text("요약")
                .compute(summary, &["partner_id.name", "note"])
                .stored(),
        )
        .field(
            "guest_id",
            many2one("손님", "shop.partner")
                .limit_to(field("email").ne(""))
                .tracked(),
        )
        .field("guest_ids", many2many("손님들", "shop.partner").tracked())
        .done()
        .unwrap();
    open(b).unwrap()
}

fn summary(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let name = tx.link_label("shop.order", *id, "partner_id")?;
        let note = tx.text("shop.order", *id, "note")?;
        tx.assign("shop.order", *id, "summary", format!("{name} {note}"))?;
    }
    Ok(())
}

fn clerk(shop: &mut Shop) -> Ctx {
    Ctx::user(shop.user("clerk", &["shop.clerk"]).unwrap())
}

#[test]
fn a_document_does_not_say_the_name_of_a_hidden_record() {
    let mut shop = shop();
    let (kim, lee, tea) = (shop.kim, shop.lee, shop.tea);
    let of_kim = shop.order(&[(tea, 1)]).unwrap();
    let of_lee = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| tx.set("shop.order", of_lee, "partner_id", lee))
        .unwrap();
    let lee_name = shop.run(|tx| tx.label("shop.partner", lee)).unwrap();
    let clerk = clerk(&mut shop);
    shop.db
        .run(&clerk, |tx| {
            assert_eq!(tx.link_label("shop.order", of_kim, "partner_id")?, HIDDEN);
            assert_eq!(tx.link_label("shop.order", of_lee, "partner_id")?, lee_name);
            assert_eq!(tx.name_of("shop.partner", kim)?, HIDDEN);
            assert_eq!(tx.name_of("shop.partner", lee)?, lee_name);
            let groups = tx.group("shop.order", Domain::All, &["partner_id"], &[])?;
            let mut labels: Vec<String> = groups.iter().map(|it| it.labels[0].clone()).collect();
            labels.sort();
            let mut wanted = vec![HIDDEN.to_string(), lee_name.clone()];
            wanted.sort();
            assert_eq!(labels, wanted);
            // A program that has to know the name asks with all rights.
            let real = tx.sudo(|tx| tx.link_label("shop.order", of_kim, "partner_id"))?;
            assert_eq!(real, "김가네");
            Ok(())
        })
        .unwrap();
    let real = shop.run(|tx| tx.link_label("shop.order", of_kim, "partner_id"));
    assert_eq!(real.unwrap(), "김가네");
}

#[test]
fn nobody_finds_a_hidden_name_by_searching_or_sorting() {
    let mut shop = shop();
    let (lee, tea) = (shop.lee, shop.tea);
    let of_kim = shop.order(&[(tea, 1)]).unwrap();
    let mut others = Vec::new();
    for _ in 0..2 {
        let id = shop.order(&[(tea, 1)]).unwrap();
        shop.run(|tx| tx.set("shop.order", id, "partner_id", lee))
            .unwrap();
        others.push(id);
    }
    let clerk = clerk(&mut shop);
    let find = |tx: &mut Tx| {
        let count = |tx: &mut Tx, domain: Domain| tx.count("shop.order", domain);
        Ok((
            count(tx, field("partner_id").contains("김"))?,
            count(tx, field("partner_id").starts_with("김"))?,
            count(tx, field("partner_id").contains("김").trusted())?,
        ))
    };
    assert_eq!(shop.db.run(&clerk, find), Ok((0, 0, 0)));
    assert_eq!(shop.run(find), Ok((1, 1, 1)));
    // The place in a list would tell the first letters.
    let sorted = |order: &'static str| {
        move |tx: &mut Tx| tx.page("shop.order", &Query::new(Domain::All).order(order))
    };
    for order in ["partner_id, id", "partner_id desc, id"] {
        let seen = shop.db.run(&clerk, sorted(order)).unwrap();
        // What is unknown stands where an empty value stands.
        let place = seen.iter().position(|id| *id == of_kim);
        let wanted = if order.contains("desc") {
            0
        } else {
            others.len()
        };
        assert_eq!(place, Some(wanted), "{order}");
    }
}

#[test]
fn the_history_tells_a_name_only_to_who_may_read_it() {
    let mut shop = shop();
    let (kim, lee, tea) = (shop.kim, shop.lee, shop.tea);
    let id = shop.order(&[(tea, 1)]).unwrap();
    let park = shop
        .run(|tx| {
            tx.create(
                "shop.partner",
                vals! { "name" => "박가네", "email" => "park@shop.example" },
            )
        })
        .unwrap();
    for partner in [lee, park, kim] {
        shop.run(|tx| tx.set("shop.order", id, "partner_id", partner))
            .unwrap();
    }
    let clerk = clerk(&mut shop);
    let told = |tx: &mut Tx| {
        let mut found = Vec::new();
        for entry in tx.history("shop.order", id)? {
            for change in entry.changes {
                if change.label == "거래처" {
                    found.push((change.old, change.new));
                }
            }
        }
        Ok(found)
    };
    let pair = |old: &str, new: &str| (old.to_string(), new.to_string());
    let lee_name = shop.run(|tx| tx.label("shop.partner", lee)).unwrap();
    assert_eq!(
        shop.run(told).unwrap(),
        [
            pair("박가네", "김가네"),
            pair(&lee_name, "박가네"),
            pair("김가네", &lee_name)
        ]
    );
    assert_eq!(
        shop.db.run(&clerk, told).unwrap(),
        [
            pair("박가네", HIDDEN),
            pair(&lee_name, "박가네"),
            pair(HIDDEN, &lee_name)
        ]
    );
    // What is not saved yet is told in the same way, and what is gone is known to who saw all of them.
    let seen = shop.db.run(&clerk, |tx| {
        tx.sudo(|tx| tx.set("shop.order", id, "partner_id", lee))?;
        told(tx)
    });
    assert_eq!(seen.unwrap()[0], pair(HIDDEN, &lee_name));
    shop.run(|tx| tx.set("shop.order", id, "partner_id", lee))
        .unwrap();
    shop.run(|tx| tx.delete("shop.partner", &[park])).unwrap();
    assert_eq!(shop.run(told).unwrap()[2], pair(&lee_name, "박가네"));
    // One hidden name for another is no change that they could understand.
    assert_eq!(
        shop.db.run(&clerk, told).unwrap(),
        [
            pair(HIDDEN, &lee_name),
            pair(&lee_name, HIDDEN),
            pair(HIDDEN, &lee_name)
        ]
    );
}

#[test]
fn a_message_does_not_say_a_hidden_name() {
    let mut shop = shop();
    let (kim, tea) = (shop.kim, shop.tea);
    let id = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| tx.set("shop.partner", kim, "email", ""))
        .unwrap();
    let clerk = clerk(&mut shop);
    let text = refused(shop.db.run(&clerk, |tx| {
        tx.sudo(|tx| tx.set("shop.order", id, "guest_id", kim))
    }));
    assert!(text.contains("손님") && !text.contains("김가네"), "{text}");
    let text = refused(shop.run(|tx| tx.set("shop.order", id, "guest_id", kim)));
    assert!(text.contains("김가네"), "{text}");
    // A name is missing, and the record that lacks it is hidden.
    let text = refused(
        shop.db
            .run(&clerk, |tx| tx.sudo(|tx| tx.delete("shop.partner", &[kim]))),
    );
    assert!(!text.contains("김가네"), "{text}");
}

/// Computed texts are the same whoever caused them to be computed.
#[test]
fn a_computation_does_not_depend_on_who_looks() {
    let mut shop = shop();
    let (kim, tea) = (shop.kim, shop.tea);
    let id = shop.order(&[(tea, 1)]).unwrap();
    let clerk = clerk(&mut shop);
    shop.db
        .run(&clerk, |tx| {
            tx.set("shop.order", id, "note", "급함")?;
            let made = vals! { "partner_id" => kim, "line_ids" => vec![line(tea, 1)] };
            tx.sudo(|tx| tx.create("shop.order", made))
        })
        .unwrap();
    let summary = shop.run(|tx| tx.text("shop.order", id, "summary")).unwrap();
    assert_eq!(summary, "김가네 급함");
    shop.db.audit().unwrap();
}

/// What was noted about a record can be more than what is in its fields.
#[test]
fn a_history_can_be_for_some_who_read_the_record() {
    let mut b = builder().unwrap();
    b.group("shop.boss", "점장", &["shop.clerk"]);
    b.extend("shop.order")
        .history_for(&["shop.boss"])
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    let clerk = clerk(&mut shop);
    let boss = Ctx::user(shop.user("boss", &["shop.boss"]).unwrap());
    shop.db
        .run(&boss, |tx| {
            assert!(tx.may_see_history("shop.order")?);
            tx.post("shop.order", id, "값을 잘못 불렀다")
        })
        .unwrap();
    shop.db
        .run(&clerk, |tx| {
            assert_eq!(tx.text("shop.order", id, "state")?, "draft");
            assert!(!tx.may_see_history("shop.order")?);
            assert!(matches!(
                tx.history("shop.order", id),
                Err(Error::Access(_))
            ));
            assert!(matches!(
                tx.post("shop.order", id, "x"),
                Err(Error::Access(_))
            ));
            Ok(())
        })
        .unwrap();
    let notes = shop
        .db
        .run(&boss, |tx| tx.history("shop.order", id))
        .unwrap();
    assert_eq!(notes.first().unwrap().body, "값을 잘못 불렀다");
}

#[test]
fn a_history_for_an_unknown_group_is_refused_at_the_start() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .history_for(&["shop.bos"])
        .done()
        .unwrap();
    let text = refused(b.build().map(|_| ()));
    assert!(text.contains("shop.bos 그룹이 없습니다"), "{text}");
}
