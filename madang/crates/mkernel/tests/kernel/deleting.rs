//! What happens to the records around a deleted one.

use crate::shop::{Shop, builder, dec, open, refused};
use mbase::{Error, Res};
use mkernel::*;

#[test]
fn restrict_set_null_and_cascade() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    let id = shop.order(&[(tea, 1)]).unwrap();
    // The order needs its partner.
    let text = refused(shop.run(|tx| tx.delete("shop.partner", &[kim])));
    assert!(
        text.contains("'김가네'") && text.contains("'S0001'"),
        "{text}"
    );
    let line = shop
        .run(|tx| Ok(tx.links("shop.order", id, "line_ids")?[0]))
        .unwrap();
    let clerk = shop.user("clerk", &["shop.clerk"]).unwrap();
    shop.run(|tx| tx.set("shop.order", id, "user_id", clerk))
        .unwrap();
    shop.run(|tx| tx.delete("res.users", &[clerk])).unwrap();
    shop.run(|tx| {
        assert_eq!(tx.link("shop.order", id, "user_id")?, None);
        tx.delete("shop.order", &[id])?;
        assert!(!tx.exists("shop.line", line)?);
        tx.delete("shop.partner", &[kim])
    })
    .unwrap();
    shop.db.audit().unwrap();
}

#[test]
fn what_goes_together_does_not_hold_itself_back() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    let id = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| {
        let child = tx.create(
            "shop.partner",
            vals! { "name" => "아래", "parent_id" => kim },
        )?;
        assert!(
            refused(tx.attempt(|tx| tx.delete("shop.partner", &[kim]))).starts_with("invalid:")
        );
        tx.delete("shop.order", &[id])?;
        tx.delete("shop.partner", &[kim, child])
    })
    .unwrap();
}

#[test]
fn a_deleted_id_does_not_come_back() {
    let mut shop = Shop::new().unwrap();
    let new = |shop: &mut Shop| {
        shop.run(|tx| tx.create("shop.tag", vals! { "name" => "표" }))
            .unwrap()
    };
    let first = new(&mut shop);
    shop.run(|tx| tx.delete("shop.tag", &[first])).unwrap();
    assert_eq!(new(&mut shop), first + 1);
    assert!(
        refused(shop.run(|tx| tx.set("shop.tag", first, "name", "?"))).starts_with("not found:")
    );
    assert!(refused(shop.run(|tx| tx.delete("shop.tag", &[first]))).starts_with("not found:"));
    let lost = shop.run(|tx| {
        tx.create(
            "shop.partner",
            vals! { "name" => "?", "tag_ids" => vec![first] },
        )
    });
    assert!(refused(lost).starts_with("not found:"));
}

fn keep_dear_lines(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.dec("shop.line", *id, "subtotal")? > dec(100_000) {
            return Err(Error::Invalid("비싼 줄은 지울 수 없습니다.".to_string()));
        }
    }
    Ok(())
}

fn drop_empty_tags(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        for tag in tx.links("shop.partner", *id, "tag_ids")? {
            if tx.int("shop.tag", tag, "partner_count")? == 1 {
                tx.delete("shop.tag", &[tag])?;
            }
        }
    }
    Ok(())
}

#[test]
fn guards_also_run_for_what_goes_along() {
    let mut b = builder().unwrap();
    b.extend("shop.line")
        .on_delete(keep_dear_lines)
        .done()
        .unwrap();
    b.extend("shop.partner")
        .on_delete(drop_empty_tags)
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let (kim, lee, tea, cup) = (shop.kim, shop.lee, shop.tea, shop.cup);
    let dear = shop.order(&[(cup, 10)]).unwrap();
    let cheap = shop.order(&[(tea, 1)]).unwrap();
    assert_eq!(
        refused(shop.run(|tx| tx.delete("shop.order", &[dear]))),
        "invalid: 비싼 줄은 지울 수 없습니다."
    );
    shop.run(|tx| tx.delete("shop.order", &[cheap])).unwrap();
    // A guard may change records too.
    shop.run(|tx| {
        let own = tx.create(
            "shop.tag",
            vals! { "name" => "혼자", "partner_ids" => vec![lee] },
        )?;
        let shared = tx.create(
            "shop.tag",
            vals! { "name" => "함께", "partner_ids" => vec![kim, lee] },
        )?;
        tx.delete("shop.partner", &[lee])?;
        assert!(!tx.exists("shop.tag", own)?);
        assert_eq!(tx.links("shop.tag", shared, "partner_ids")?, vec![kim]);
        Ok(())
    })
    .unwrap();
    shop.db.audit().unwrap();
}

#[test]
fn an_extension_goes_with_what_it_extends() {
    let mut shop = Shop::new().unwrap();
    shop.run(|tx| {
        let member = tx.create("shop.member", vals! { "name" => "최", "card" => "7" })?;
        let partner = tx.link("shop.member", member, "partner_id")?.unwrap_or(0);
        assert_eq!(tx.text("shop.partner", partner, "name")?, "최");
        tx.delete("shop.member", &[member])?;
        assert!(tx.exists("shop.partner", partner)?);
        let member = tx.create(
            "shop.member",
            vals! { "partner_id" => partner, "card" => "8" },
        )?;
        assert_eq!(tx.text("shop.member", member, "full_name")?, "최");
        tx.delete("shop.partner", &[partner])?;
        assert!(!tx.exists("shop.member", member)?);
        Ok(())
    })
    .unwrap();
    shop.db.audit().unwrap();
}

#[test]
fn records_that_the_program_needs_stay() {
    let mut shop = Shop::new().unwrap();
    let tea = shop.tea;
    assert!(refused(shop.run(|tx| tx.delete("res.users", &[1]))).starts_with("invalid:"));
    shop.run(|tx| {
        let id = tx.seed("shop.sample", "shop.tag", vals! { "name" => "기본" })?;
        assert_eq!(tx.xid("shop.sample")?, id);
        assert_eq!(
            tx.seed("shop.sample", "shop.tag", vals! { "name" => "다른" })?,
            id
        );
        assert!(refused(tx.attempt(|tx| tx.delete("shop.tag", &[id]))).starts_with("invalid:"));
        Ok(())
    })
    .unwrap();
    // The author of a record can only be switched off.
    let clerk = shop.user("clerk", &["shop.clerk"]).unwrap();
    let kim = shop.kim;
    shop.db
        .run(&Ctx::user(clerk), |tx| {
            tx.create("shop.order", crate::shop::order(kim, &[(tea, 1)]))
        })
        .unwrap();
    assert!(refused(shop.run(|tx| tx.delete("res.users", &[clerk]))).contains("사용을 중지"));
}
