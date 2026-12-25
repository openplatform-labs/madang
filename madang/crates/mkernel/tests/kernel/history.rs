//! The history of tracked fields.

use crate::shop::{Shop, builder, dec, open, refused};
use mbase::Res;
use mkernel::*;

fn last(shop: &mut Shop, id: i64) -> LogEntry {
    shop.run(|tx| Ok(tx.history("shop.order", id)?.remove(0)))
        .unwrap()
}

#[test]
fn a_transaction_leaves_one_entry_with_real_changes() {
    let mut shop = Shop::new().unwrap();
    let (tea, lee) = (shop.tea, shop.lee);
    let id = shop.order(&[(tea, 1)]).unwrap();
    assert_eq!(last(&mut shop, id).kind, "created");
    shop.run(|tx| {
        let line = tx.links("shop.order", id, "line_ids")?[0];
        for quantity in 2..5 {
            tx.set("shop.line", line, "quantity", quantity)?;
            assert_eq!(tx.dec("shop.order", id, "total")?, dec(1500 * quantity));
        }
        tx.write(
            "shop.order",
            &[id],
            vals! { "partner_id" => lee, "state" => "open", "note" => "x" },
        )
    })
    .unwrap();
    let entry = last(&mut shop, id);
    assert_eq!(
        (entry.kind.as_str(), entry.user.as_str()),
        ("changed", "시스템")
    );
    let changes: Vec<(&str, &str, &str)> = entry
        .changes
        .iter()
        .map(|it| (it.label.as_str(), it.old.as_str(), it.new.as_str()))
        .collect();
    assert_eq!(
        changes,
        [
            ("거래처", "김가네", "이가네"),
            ("상태", "초안", "확정"),
            ("합계", "1,500", "6,000")
        ]
    );
}

#[test]
fn a_value_that_comes_back_leaves_nothing() {
    let mut shop = Shop::new().unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| {
        tx.set("shop.order", id, "state", "open")?;
        tx.set("shop.order", id, "state", "draft")
    })
    .unwrap();
    assert_eq!(last(&mut shop, id).kind, "created");
}

#[test]
fn notes_and_what_is_left_after_deleting() {
    let mut shop = Shop::new().unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    let reader = shop.user("clerk", &["shop.clerk"]).unwrap();
    let guest = shop.user("guest", &["base.user"]).unwrap();
    shop.db
        .run(&Ctx::user(reader), |tx| {
            tx.post("shop.order", id, "전화 바람")
        })
        .unwrap();
    let entry = last(&mut shop, id);
    assert_eq!(
        (entry.body.as_str(), entry.user.as_str()),
        ("전화 바람", "clerk")
    );
    let denied = shop
        .db
        .run(&Ctx::user(guest), |tx| tx.post("shop.order", id, "?"));
    assert!(refused(denied).starts_with("access:"));
    assert!(refused(shop.run(|tx| tx.post("shop.tag", 1, "?"))).starts_with("bug:"));
    shop.run(|tx| {
        tx.delete("shop.order", &[id])?;
        assert_eq!(tx.count("mail.log", field("model").eq("shop.order"))?, 0);
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_transaction_sees_its_own_entry() {
    let mut shop = Shop::new().unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    let seen = shop
        .run(|tx| {
            tx.set("shop.order", id, "state", "open")?;
            tx.post("shop.order", id, "확인했습니다.")?;
            tx.history("shop.order", id)
        })
        .unwrap();
    let mut later = shop.run(|tx| tx.history("shop.order", id)).unwrap();
    assert_eq!(seen.len(), 3);
    assert_eq!((seen[0].id, seen[0].changes.len()), (0, 1));
    later[0].id = 0;
    assert_eq!(seen, later);
}

#[test]
fn a_new_record_has_its_first_entry_at_once() {
    let mut shop = Shop::new().unwrap();
    let (kim, lee) = (shop.kim, shop.lee);
    let seen = shop
        .run(|tx| {
            let id = tx.create("shop.order", vals! { "partner_id" => kim })?;
            tx.set("shop.order", id, "partner_id", lee)?;
            tx.history("shop.order", id)
        })
        .unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(
        (seen[0].kind.as_str(), seen[0].changes.len()),
        ("created", 0)
    );
}

/// Tags of partners are tracked, and secret ones are for nobody but the system.
fn with_secret_tags() -> Shop {
    let mut b = builder().unwrap();
    b.extend("shop.tag")
        .field("is_secret", boolean("비공개"))
        .restrict("r", field("is_secret").eq(false))
        .done()
        .unwrap();
    b.extend("shop.partner")
        .change("tag_ids", |field| field.tracked())
        .done()
        .unwrap();
    open(b).unwrap()
}

fn tag(shop: &mut Shop, name: &str, is_secret: bool) -> i64 {
    let vals = vals! { "name" => name, "is_secret" => is_secret };
    shop.run(|tx| tx.create("shop.tag", vals)).unwrap()
}

#[test]
fn the_history_names_only_what_the_reader_may_read() {
    let mut shop = with_secret_tags();
    let kim = shop.kim;
    let clerk = Ctx::user(shop.user("clerk", &["shop.clerk"]).unwrap());
    let open_tag = tag(&mut shop, "단골", false);
    let secret = tag(&mut shop, "체납\n주의", true);
    let other = tag(&mut shop, "소송 중", true);
    let told = |tx: &mut Tx| -> Res<Vec<(String, String)>> {
        let mut found = Vec::new();
        for entry in tx.history("shop.partner", kim)? {
            for change in entry.changes {
                found.push((change.old, change.new));
            }
        }
        Ok(found)
    };
    let pair = |old: &str, new: &str| (old.to_string(), new.to_string());
    let steps = [
        vec![open_tag, secret],
        vec![open_tag, other],
        vec![other],
        vec![],
    ];
    for tags in steps {
        shop.run(|tx| tx.set("shop.partner", kim, "tag_ids", tags))
            .unwrap();
    }
    assert_eq!(
        shop.db.run(&clerk, told).unwrap(),
        [
            pair("1건", ""),
            pair("단골 외 1건", "1건"),
            // One secret tag instead of another is nothing to tell.
            pair("", "단골 외 1건"),
        ]
    );
    let all = shop.run(told).unwrap();
    assert_eq!(all[3], pair("", "단골, 체납 주의"));
    assert_eq!(all[2], pair("단골, 체납 주의", "단골, 소송 중"));

    // The same before it is written, with the changes of the reader's own transaction.
    let seen = shop.db.run(&clerk, |tx| {
        tx.sudo(|tx| tx.set("shop.partner", kim, "tag_ids", vec![open_tag, secret]))?;
        told(tx)
    });
    assert_eq!(seen.unwrap()[0], pair("", "단골 외 1건"));

    // Nobody knows any more whether the clerk might have read a tag that is gone.
    shop.run(|tx| tx.delete("shop.tag", &[open_tag, secret]))
        .unwrap();
    assert_eq!(shop.db.run(&clerk, told).unwrap()[1], pair("", "2건"));
    assert_eq!(shop.run(told).unwrap()[1], pair("", "단골, 체납 주의"));
}

#[test]
fn where_nothing_is_secret_the_history_keeps_the_names_of_what_is_gone() {
    let mut b = builder().unwrap();
    b.extend("shop.partner")
        .change("tag_ids", |field| field.tracked())
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let kim = shop.kim;
    let clerk = Ctx::user(shop.user("clerk", &["shop.clerk"]).unwrap());
    let tag = shop
        .run(|tx| {
            let tag = tx.create("shop.tag", vals! { "name" => "단골" })?;
            tx.set("shop.partner", kim, "tag_ids", vec![tag])?;
            Ok(tag)
        })
        .unwrap();
    shop.run(|tx| tx.delete("shop.tag", &[tag])).unwrap();
    let history = shop.db.run(&clerk, |tx| tx.history("shop.partner", kim));
    let first = &history.unwrap()[1].changes[0];
    assert_eq!((first.old.as_str(), first.new.as_str()), ("", "단골"));
}

#[test]
fn the_latest_entries_are_the_first_that_the_reader_sees() {
    let mut shop = Shop::new().unwrap();
    let kim = shop.kim;
    let clerk = Ctx::user(shop.user("clerk", &["shop.clerk"]).unwrap());
    // The limit is for managers, so every second entry is nothing for a clerk.
    for number in 1..=5 {
        shop.run(|tx| tx.post("shop.partner", kim, &number.to_string()))
            .unwrap();
        shop.run(|tx| tx.set("shop.partner", kim, "limit", number))
            .unwrap();
    }
    let latest = |limit: usize| {
        move |tx: &mut Tx| {
            let entries = tx.latest_history("shop.partner", kim, limit)?;
            Ok(entries.into_iter().map(|it| it.body).collect::<Vec<_>>())
        }
    };
    assert_eq!(shop.db.run(&clerk, latest(3)).unwrap(), ["5", "4", "3"]);
    assert_eq!(shop.run(latest(3)).unwrap(), ["", "5", ""]);
    assert!(shop.run(latest(0)).unwrap().is_empty());
    // What the transaction has changed itself is the latest of all.
    let own = shop.run(|tx| {
        tx.set("shop.partner", kim, "limit", 9)?;
        tx.latest_history("shop.partner", kim, 1)
    });
    assert_eq!(own.unwrap()[0].id, 0);
    let all = shop.db.run(&clerk, |tx| {
        Ok((
            tx.history("shop.partner", kim)?,
            tx.latest_history("shop.partner", kim, 99)?,
        ))
    });
    let (all, latest) = all.unwrap();
    assert_eq!(all, latest);
}
