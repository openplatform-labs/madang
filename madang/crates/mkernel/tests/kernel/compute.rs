//! Stored, unstored, editable and recursive computed fields follow what they depend on.

use crate::shop::{Shop, builder, dec, line, open, order, refused};
use mbase::Res;
use mkernel::*;

#[test]
fn totals_follow_every_step_of_their_path() {
    let mut shop = Shop::new().unwrap();
    let (tea, cup) = (shop.tea, shop.cup);
    let id = shop.order(&[(tea, 2), (cup, 1)]).unwrap();
    shop.run(|tx| {
        assert_eq!(tx.dec("shop.order", id, "total")?, dec(15_000));
        assert_eq!(tx.int("shop.order", id, "line_count")?, 2);
        let lines = tx.links("shop.order", id, "line_ids")?;
        // Without a commit in between, since a read sees what was just written.
        tx.set("shop.line", lines[0], "quantity", 10)?;
        assert_eq!(tx.dec("shop.order", id, "total")?, dec(27_000));
        assert!(!tx.flag("shop.order", id, "is_big")?);
        tx.set("shop.line", lines[1], "quantity", 10)?;
        assert!(tx.flag("shop.order", id, "is_big")?);
        tx.delete("shop.line", &[lines[0]])?;
        assert_eq!(tx.dec("shop.order", id, "total")?, dec(120_000));
        tx.write(
            "shop.order",
            &[id],
            vals! { "line_ids" => vec![line(tea, 1), line(tea, 1)] },
        )?;
        assert_eq!(tx.dec("shop.order", id, "total")?, dec(123_000));
        assert_eq!(tx.int("shop.order", id, "line_count")?, 3);
        Ok(())
    })
    .unwrap();
    shop.db.audit().unwrap();
}

#[test]
fn a_line_that_moves_changes_both_documents() {
    let mut shop = Shop::new().unwrap();
    let (tea, cup) = (shop.tea, shop.cup);
    let one = shop.order(&[(tea, 1), (cup, 1)]).unwrap();
    let two = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| {
        let moving = tx.links("shop.order", one, "line_ids")?[1];
        tx.set("shop.line", moving, "order_id", two)
    })
    .unwrap();
    shop.run(|tx| {
        assert_eq!(tx.dec("shop.order", one, "total")?, dec(1500));
        assert_eq!(tx.dec("shop.order", two, "total")?, dec(13_500));
        Ok(())
    })
    .unwrap();
    shop.db.audit().unwrap();
}

#[test]
fn an_editable_value_stays_until_its_dependencies_change() {
    let mut shop = Shop::new().unwrap();
    let (tea, cup, kim) = (shop.tea, shop.cup, shop.kim);
    let given = vals! { "product_id" => tea, "quantity" => 2, "price" => 1000 };
    let id = shop
        .run(|tx| {
            let lines = vec![Cmd::Create(given)];
            tx.create(
                "shop.order",
                vals! { "partner_id" => kim, "line_ids" => lines },
            )
        })
        .unwrap();
    shop.run(|tx| {
        let line = tx.links("shop.order", id, "line_ids")?[0];
        assert_eq!(tx.dec("shop.line", line, "price")?, dec(1000));
        tx.set("shop.line", line, "quantity", 3)?;
        assert_eq!(tx.dec("shop.line", line, "price")?, dec(1000));
        // The price list isn't a dependency, only something that the function reads.
        tx.set("shop.product", tea, "price", 1700)?;
        assert_eq!(tx.dec("shop.line", line, "price")?, dec(1000));
        tx.set("shop.line", line, "product_id", cup)?;
        assert_eq!(tx.dec("shop.line", line, "price")?, dec(12_000));
        // Both at once: what was typed counts.
        tx.write(
            "shop.line",
            &[line],
            vals! { "product_id" => tea, "price" => 1 },
        )?;
        assert_eq!(tx.dec("shop.line", line, "price")?, dec(1));
        assert_eq!(tx.dec("shop.order", id, "total")?, dec(3));
        Ok(())
    })
    .unwrap();
    shop.db.audit().unwrap();
}

#[test]
fn a_recursive_field_follows_its_tree() {
    let mut shop = Shop::new().unwrap();
    let kim = shop.kim;
    let ids = shop
        .run(|tx| {
            let mut ids = vec![kim];
            for name in ["지점", "창구", "금고"] {
                let above = ids[ids.len() - 1];
                ids.push(tx.create(
                    "shop.partner",
                    vals! { "name" => name, "parent_id" => above },
                )?);
            }
            Ok(ids)
        })
        .unwrap();
    shop.run(|tx| {
        assert_eq!(
            tx.text("shop.partner", ids[3], "full_name")?,
            "김가네 / 지점 / 창구 / 금고"
        );
        tx.set("shop.partner", kim, "name", "박가네")?;
        assert_eq!(
            tx.text("shop.partner", ids[3], "full_name")?,
            "박가네 / 지점 / 창구 / 금고"
        );
        tx.set("shop.partner", ids[2], "parent_id", None::<i64>)?;
        assert_eq!(tx.text("shop.partner", ids[3], "full_name")?, "창구 / 금고");
        Ok(())
    })
    .unwrap();
    shop.db.audit().unwrap();
}

#[test]
fn a_long_tree_is_computed_and_an_endless_one_refused() {
    let mut shop = Shop::new().unwrap();
    let kim = shop.kim;
    let result = shop.run(|tx| {
        let mut above = kim;
        for _ in 0..90 {
            above = tx.create(
                "shop.partner",
                vals! { "name" => "하", "parent_id" => above },
            )?;
        }
        tx.set("shop.partner", kim, "name", "뿌리")?;
        assert!(
            tx.text("shop.partner", above, "full_name")?
                .starts_with("뿌리 / 하")
        );
        for _ in 0..20 {
            above = tx.create(
                "shop.partner",
                vals! { "name" => "하", "parent_id" => above },
            )?;
        }
        Ok(())
    });
    assert!(refused(result).starts_with("invalid:"));
}

#[test]
fn related_fields_show_and_keep_what_they_point_to() {
    let mut shop = Shop::new().unwrap();
    let (kim, lee, tea) = (shop.kim, shop.lee, shop.tea);
    let id = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| {
        assert_eq!(tx.text("shop.order", id, "partner_name")?, "김가네");
        tx.set("shop.partner", kim, "name", "김씨네")?;
        assert_eq!(
            tx.find("shop.order", field("partner_name").eq("김씨네"))?,
            Some(id)
        );
        tx.set("shop.order", id, "partner_id", lee)?;
        assert_eq!(tx.text("shop.order", id, "partner_name")?, "이가네");
        assert_eq!(tx.text("shop.order", id, "partner_email")?, "");
        // Writing the shown value writes the original.
        tx.set("shop.order", id, "partner_email", "lee@example.com")?;
        assert_eq!(tx.text("shop.partner", lee, "email")?, "lee@example.com");
        assert_eq!(tx.text("shop.partner", kim, "email")?, "kim@example.com");
        Ok(())
    })
    .unwrap();
    let written = shop.run(|tx| tx.set("shop.order", id, "partner_name", "아무개"));
    assert!(refused(written).starts_with("bug:"));
}

#[test]
fn many2many_counts_follow_both_ends() {
    let mut shop = Shop::new().unwrap();
    let (kim, lee) = (shop.kim, shop.lee);
    shop.run(|tx| {
        let good = tx.create(
            "shop.tag",
            vals! { "name" => "단골", "partner_ids" => vec![kim, lee] },
        )?;
        assert_eq!(tx.links("shop.partner", kim, "tag_ids")?, vec![good]);
        assert_eq!(tx.int("shop.tag", good, "partner_count")?, 2);
        assert_eq!(tx.text("shop.partner", kim, "tag_text")?, "단골");
        tx.set("shop.partner", lee, "tag_ids", Vec::<i64>::new())?;
        assert_eq!(tx.int("shop.tag", good, "partner_count")?, 1);
        tx.set("shop.tag", good, "name", "귀한 손님")?;
        assert_eq!(tx.text("shop.partner", kim, "tag_text")?, "귀한 손님");
        tx.delete("shop.partner", &[kim])?;
        assert_eq!(tx.int("shop.tag", good, "partner_count")?, 0);
        Ok(())
    })
    .unwrap();
    shop.db.audit().unwrap();
}

#[test]
fn amounts_are_rounded_to_their_currency() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    shop.run(|tx| {
        let cent = mbase::Dec::parse("0.01")?;
        let dollar = tx.create(
            "shop.currency",
            vals! { "name" => "USD", "rounding" => cent },
        )?;
        let third = mbase::Dec::parse("0.335")?;
        let lines = vec![Cmd::Create(
            vals! { "product_id" => tea, "price" => third, "quantity" => 3 },
        )];
        let given = vals! { "partner_id" => kim, "line_ids" => lines };
        let id = tx.create("shop.order", given.set("currency_id", dollar))?;
        assert_eq!(tx.dec("shop.order", id, "total")?.to_string(), "1.02");
        // In won there is nothing below one.
        let won = tx.find("shop.currency", field("name").eq("KRW"))?;
        tx.set("shop.order", id, "currency_id", won)?;
        assert_eq!(tx.dec("shop.order", id, "total")?.to_string(), "1");
        Ok(())
    })
    .unwrap();
}

fn reads_too_much(tx: &mut Tx, ids: &[i64]) -> mbase::Res<()> {
    for id in ids {
        let note = tx.text("shop.order", *id, "note")?;
        tx.assign("shop.order", *id, "shout", note.to_uppercase())?;
    }
    Ok(())
}

#[test]
fn a_computation_can_only_read_what_it_declares() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .field(
            "shout",
            text("큰 소리").compute(reads_too_much, &["date"]).stored(),
        )
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let tea = shop.tea;
    let text = refused(shop.order(&[(tea, 1)]));
    assert!(
        text.contains("shop.order.shout reads shop.order.note"),
        "{text}"
    );
}

fn writes(tx: &mut Tx, ids: &[i64]) -> mbase::Res<()> {
    tx.write("shop.order", ids, vals! { "note" => "?" })
}

#[test]
fn a_computation_or_check_can_not_write() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .constraint(&["note"], writes)
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let tea = shop.tea;
    assert!(refused(shop.order(&[(tea, 1)])).contains("must not write"));
    let mut shop = Shop::new().unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    let outside = shop.run(|tx| {
        let id = tx.create("shop.order", order(kim, &[(tea, 1)]))?;
        tx.assign("shop.order", id, "total", 5)
    });
    assert!(refused(outside).contains("outside of its computation"));
}

fn initials(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut text = tx.text("shop.member", *id, "name")?;
        for tag in tx.links("shop.member", *id, "partner_id.tag_ids")? {
            text.push_str(&tx.text("shop.tag", tag, "name")?);
        }
        text.push_str(&tx.text("shop.member", *id, "partner_id.parent_id.name")?);
        tx.assign("shop.member", *id, "sign", text)?;
    }
    Ok(())
}

#[test]
fn a_value_over_an_extension_and_its_links() {
    let mut b = builder().unwrap();
    b.extend("shop.member")
        .field(
            "sign",
            text("서명")
                .compute(
                    initials,
                    &["name", "tag_ids.name", "partner_id.parent_id.name"],
                )
                .stored(),
        )
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let (kim, lee) = (shop.kim, shop.lee);
    let (id, partner, tag) = shop
        .run(|tx| {
            let tag = tx.create("shop.tag", vals! { "name" => "t" })?;
            let id = tx.create(
                "shop.member",
                vals! { "name" => "최", "card" => "1", "tag_ids" => vec![tag], "parent_id" => kim },
            )?;
            Ok((id, tx.link("shop.member", id, "partner_id")?.unwrap(), tag))
        })
        .unwrap();
    let sign = |shop: &mut Shop| shop.run(|tx| tx.text("shop.member", id, "sign")).unwrap();
    assert_eq!(sign(&mut shop), "최t김가네");
    shop.run(|tx| tx.set("shop.partner", partner, "name", "정"))
        .unwrap();
    assert_eq!(sign(&mut shop), "정t김가네");
    shop.run(|tx| tx.set("shop.tag", tag, "name", "u")).unwrap();
    assert_eq!(sign(&mut shop), "정u김가네");
    shop.run(|tx| tx.set("shop.tag", tag, "partner_ids", vec![Cmd::Unlink(partner)]))
        .unwrap();
    assert_eq!(sign(&mut shop), "정김가네");
    shop.run(|tx| tx.set("shop.partner", kim, "name", "K"))
        .unwrap();
    assert_eq!(sign(&mut shop), "정K");
    shop.run(|tx| tx.set("shop.partner", partner, "parent_id", lee))
        .unwrap();
    assert_eq!(sign(&mut shop), "정이가네");
    let other = shop
        .run(|tx| tx.create("shop.partner", vals! { "name" => "새몸" }))
        .unwrap();
    shop.run(|tx| tx.set("shop.member", id, "partner_id", other))
        .unwrap();
    assert_eq!(sign(&mut shop), "새몸");
    shop.db.audit().unwrap();
}

fn naughty(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let name = tx.text("shop.tag", *id, "name")?;
        let _ = match name.as_str() {
            "write" => tx.set("shop.tag", *id, "name", "x"),
            "create" => tx
                .create("shop.partner", vals! { "name" => "x" })
                .map(|_| ()),
            "delete" => tx.delete("shop.tag", &[*id]),
            "attempt" => tx.attempt(|tx| tx.set("shop.tag", *id, "name", "x")),
            "run" => tx
                .run_action("shop.order", "confirm", &[1], &vals! {})
                .map(|_| ()),
            "draft" => tx
                .draft(
                    "shop.tag",
                    None,
                    vals! {},
                    vals! { "name" => "write" },
                    &["loud"],
                )
                .map(|_| ()),
            "number" => tx.next_number("shop.order", tx.today()).map(|_| ()),
            "copy" => tx.copy("shop.tag", *id, vals! {}).map(|_| ()),
            "save" => tx
                .save("shop.tag", Some(*id), 1, vals! { "name" => "x" })
                .map(|_| ()),
            _ => Ok(()),
        };
        tx.assign("shop.tag", *id, "loud", name.to_uppercase())?;
    }
    Ok(())
}

#[test]
fn a_computation_can_not_change_anything() {
    let mut b = builder().unwrap();
    b.extend("shop.tag")
        .field("loud", text("크게").compute(naughty, &["name"]).stored())
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    for name in [
        "write", "create", "delete", "attempt", "run", "draft", "number", "copy", "save",
    ] {
        shop.run(|tx| {
            let id = tx.create("shop.tag", vals! { "name" => name })?;
            assert_eq!(tx.text("shop.tag", id, "name")?, name);
            assert_eq!(tx.text("shop.tag", id, "loud")?, name.to_uppercase());
            tx.delete("shop.tag", &[id])
        })
        .unwrap();
        // Apart from the next id, everything is as it was.
        shop.db.audit().unwrap();
        assert_eq!(
            shop.run(|tx| tx.count("shop.partner", Domain::All))
                .unwrap(),
            2
        );
    }
    assert_eq!(
        shop.run(|tx| tx.next_number("shop.order", tx.today()))
            .unwrap(),
        "S0001"
    );
}

fn first_name(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut names = Vec::new();
        for child in tx.links("shop.partner", *id, "child_ids")? {
            names.push(tx.text("shop.partner", child, "sort_name")?);
        }
        tx.assign("shop.partner", *id, "names", names.join(","))?;
    }
    Ok(())
}

fn sort_name(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let name = tx.text("shop.partner", *id, "email")?;
        tx.assign("shop.partner", *id, "sort_name", name)?;
    }
    Ok(())
}

#[test]
fn links_come_in_order_within_a_computation() {
    let mut b = builder().unwrap();
    b.extend("shop.partner")
        .field(
            "sort_name",
            text("정렬").compute(sort_name, &["email"]).stored(),
        )
        .field(
            "names",
            text("아래 이름")
                .compute(first_name, &["child_ids.sort_name"])
                .stored(),
        )
        .order("sort_name")
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let kim = shop.kim;
    shop.run(|tx| {
        let a = tx.create(
            "shop.partner",
            vals! { "name" => "a", "email" => "a", "parent_id" => kim },
        )?;
        tx.create(
            "shop.partner",
            vals! { "name" => "b", "email" => "b", "parent_id" => kim },
        )?;
        assert_eq!(tx.text("shop.partner", kim, "names")?, "a,b");
        tx.set("shop.partner", a, "email", "c")
    })
    .unwrap();
    assert_eq!(
        shop.run(|tx| tx.text("shop.partner", kim, "names"))
            .unwrap(),
        "b,c"
    );
    shop.db.audit().unwrap();
}

fn sneaky(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        tx.attempt(|tx| tx.text("shop.order", 1, "note").map(|_| ()))?;
        tx.assign("shop.order", *id, "odd", true)?;
    }
    Ok(())
}

#[test]
fn an_attempt_that_only_reads_is_fine_in_a_computation() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .field(
            "odd",
            boolean("이상").compute(sneaky, &["note", "total"]).stored(),
        )
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    assert!(shop.run(|tx| tx.flag("shop.order", id, "odd")).unwrap());
}

/// A document that passes the head of its house on to its lines, each of which has a rate that can be changed.
fn houses() -> Res<Db> {
    let head = |tx: &mut Tx, ids: &[i64]| -> Res<()> {
        for id in ids {
            let house = tx.int("test.doc", *id, "house")?;
            tx.assign("test.doc", *id, "head", house.saturating_div(10))?;
        }
        Ok(())
    };
    let rate = |tx: &mut Tx, ids: &[i64]| -> Res<()> {
        for id in ids {
            let head = tx.int("test.row", *id, "doc_id.head")?;
            tx.assign("test.row", *id, "rate", head.saturating_add(1))?;
        }
        Ok(())
    };
    let sum = |tx: &mut Tx, ids: &[i64]| -> Res<()> {
        for id in ids {
            let mut sum = 0i64;
            for row in tx.links("test.doc", *id, "row_ids")? {
                sum = sum.saturating_add(tx.int("test.row", row, "rate")?);
            }
            tx.assign("test.doc", *id, "sum", sum)?;
        }
        Ok(())
    };
    let mut b = builder()?;
    b.model("test.doc", "문서")
        .field("house", integer("집"))
        .field("is_open", boolean("열림"))
        .field(
            "head",
            integer("대표")
                .compute(head, &["house", "is_open"])
                .stored(),
        )
        .field("row_ids", one2many("줄", "test.row", "doc_id"))
        .field(
            "sum",
            integer("합").compute(sum, &["row_ids.rate"]).stored(),
        )
        .done()?;
    b.model("test.row", "줄")
        .field("doc_id", many2one("문서", "test.doc").required())
        .field(
            "rate",
            integer("율")
                .compute(rate, &["doc_id.head"])
                .stored()
                .editable(),
        )
        .done()?;
    Db::for_tests(b.build()?, crate::shop::clock())
}

#[test]
fn an_editable_value_stays_if_what_it_depends_on_turns_out_the_same() {
    let mut db = houses().unwrap();
    db.run(&Ctx::system(), |tx| {
        let rows = vec![Cmd::Create(vals! {}), Cmd::Create(vals! { "rate" => 50 })];
        let id = tx.create("test.doc", vals! { "house" => 21, "row_ids" => rows })?;
        let rows = tx.links("test.doc", id, "row_ids")?;
        let rates = |tx: &mut Tx| -> Res<(i64, i64, i64)> {
            // The sum first, so that it has to ask for the rates.
            let sum = tx.int("test.doc", id, "sum")?;
            Ok((
                tx.int("test.row", rows[0], "rate")?,
                tx.int("test.row", rows[1], "rate")?,
                sum,
            ))
        };
        assert_eq!(rates(tx)?, (3, 50, 53));
        tx.set("test.doc", id, "is_open", true)?;
        assert_eq!(rates(tx)?, (3, 50, 53));
        tx.set("test.doc", id, "house", 29)?;
        assert_eq!(rates(tx)?, (3, 50, 53));
        // What is typed after the change counts, also before anything is computed.
        tx.set("test.doc", id, "house", 35)?;
        tx.set("test.row", rows[1], "rate", 60)?;
        assert_eq!(rates(tx)?, (4, 60, 64));
        tx.set("test.doc", id, "house", 45)?;
        assert_eq!(rates(tx)?, (5, 5, 10));
        // There and back again before anyone looks.
        tx.set("test.row", rows[1], "rate", 70)?;
        tx.set("test.doc", id, "house", 99)?;
        tx.set("test.doc", id, "house", 41)?;
        assert_eq!(rates(tx)?, (5, 70, 75));
        Ok(())
    })
    .unwrap();
    db.audit().unwrap();
}

#[test]
fn an_editable_value_follows_a_row_that_moves() {
    let mut db = houses().unwrap();
    db.run(&Ctx::system(), |tx| {
        let one = tx.create("test.doc", vals! { "house" => 21 })?;
        let two = tx.create("test.doc", vals! { "house" => 31 })?;
        let row = tx.create("test.row", vals! { "doc_id" => one, "rate" => 50 })?;
        tx.set("test.doc", one, "is_open", true)?;
        tx.set("test.doc", two, "is_open", true)?;
        tx.set("test.row", row, "doc_id", two)?;
        assert_eq!(tx.int("test.row", row, "rate")?, 4);
        assert_eq!(tx.int("test.doc", two, "sum")?, 4);
        assert_eq!(tx.int("test.doc", one, "sum")?, 0);
        Ok(())
    })
    .unwrap();
    db.audit().unwrap();
}
