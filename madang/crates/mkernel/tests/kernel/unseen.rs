//! What a user may not see or do stays so, whichever way they try.

use crate::shop::{Shop, builder, dec, line, open, order, refused};
use mkernel::*;

fn guest(shop: &mut Shop, groups: &[&str]) -> Ctx {
    Ctx::user(shop.user("someone", groups).unwrap())
}

/// Partners named 김가네 are hidden from everybody, others not.
fn with_hidden_kim() -> Builder {
    let mut b = builder().unwrap();
    b.extend("shop.partner")
        .restrict("r", field("name").ne("김가네"))
        .done()
        .unwrap();
    b
}

#[test]
fn nothing_leads_to_what_is_behind_a_hidden_record() {
    let mut shop = open(with_hidden_kim()).unwrap();
    let (kim, lee, tea) = (shop.kim, shop.lee, shop.tea);
    let id = shop.order(&[(tea, 1)]).unwrap();
    let tag = shop
        .run(|tx| {
            tx.create(
                "shop.tag",
                vals! { "name" => "t", "partner_ids" => vec![kim, lee] },
            )
        })
        .unwrap();
    let clerk = guest(&mut shop, &["shop.clerk"]);
    let db = &mut shop.db;
    db.run(&clerk, |tx| {
        let mail = || field("partner_id.email").contains("kim");
        assert_eq!(tx.count("shop.order", mail())?, 0);
        assert_eq!(
            tx.count("shop.order", field("partner_id.email").starts_with("k"))?,
            0
        );
        assert_eq!(
            tx.count(
                "shop.order",
                field("partner_id.email").eq("kim@example.com")
            )?,
            0
        );
        assert_eq!(
            tx.count(
                "shop.order",
                field("partner_id").any(field("email").eq("kim@example.com"))
            )?,
            0
        );
        assert_eq!(
            tx.count(
                "shop.line",
                field("order_id.partner_id.email").eq("kim@example.com")
            )?,
            0
        );
        assert_eq!(
            tx.count("shop.tag", field("partner_ids.email").eq("kim@example.com"))?,
            0
        );
        assert_eq!(
            tx.count(
                "shop.tag",
                field("partner_ids").any(field("email").eq("kim@example.com"))
            )?,
            0
        );
        assert!(!tx.matches("shop.order", id, &mail())?);
        // The list of a tag shows neither that kim is in it nor what they are called.
        assert_eq!(tx.count("shop.tag", field("partner_ids").eq(kim))?, 0);
        assert_eq!(
            tx.count("shop.tag", field("partner_ids").contains("김"))?,
            0
        );
        // The opposite tells no more.
        assert_eq!(
            tx.count(
                "shop.order",
                field("partner_id.email").ne("kim@example.com")
            )?,
            1
        );
        assert_eq!(
            tx.count("shop.order", field("partner_id.email").ne("other"))?,
            1
        );
        // What the order itself says may be known.
        assert_eq!(tx.count("shop.order", field("partner_id").eq(kim))?, 1);
        assert_eq!(
            tx.count("shop.order", field("partner_email").eq("kim@example.com"))?,
            1
        );
        let groups = tx.group(
            "shop.order",
            Domain::All,
            &["partner_id.email"],
            &["partner_id.family_size"],
        )?;
        assert_eq!(groups[0].keys, vec![Value::Null]);
        assert_eq!(groups[0].sums, vec![dec(0)]);
        assert_eq!(tx.search("shop.order", groups[0].domain.clone())?, vec![id]);
        assert!(refused(tx.links("shop.tag", tag, "partner_ids.order_ids")).starts_with("access:"));
        assert!(
            refused(tx.sum("shop.order", &[id], "partner_id.family_size")).starts_with("access:")
        );
        assert!(refused(tx.get("shop.order", id, "partner_id.email")).starts_with("access:"));
        let rows = tx.read(
            "shop.order",
            &[id],
            &["partner_id.email", "partner_id", "total"],
        )?;
        assert_eq!(
            rows[0],
            vec![Value::Null, Value::Ref(kim), dec(1500).into()]
        );
        assert_eq!(
            tx.read("shop.tag", &[tag], &["partner_ids"])?[0],
            vec![Value::Refs(vec![lee])]
        );
        let step = tx.draft(
            "shop.order",
            Some(id),
            vals! {},
            vals! { "note" => "x" },
            &["partner_id.email"],
        )?;
        assert_eq!(step.values["partner_id.email"], Value::Null);
        assert!(refused(tx.copy("shop.partner", kim, vals! {})).starts_with("access:"));
        assert!(refused(tx.actions("shop.partner", kim)).starts_with("access:"));
        assert!(refused(tx.history("shop.partner", kim)).starts_with("access:"));
        Ok(())
    })
    .unwrap();
}

#[test]
fn sorting_does_not_tell_what_is_hidden() {
    let mut shop = open(with_hidden_kim()).unwrap();
    let (lee, tea) = (shop.lee, shop.tea);
    let one = shop.order(&[(tea, 1)]).unwrap();
    let two = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| tx.write("shop.order", &[two], vals! { "partner_id" => lee }))
        .unwrap();
    shop.run(|tx| tx.set("shop.partner", lee, "email", "z"))
        .unwrap();
    let clerk = guest(&mut shop, &["shop.clerk"]);
    let by = Query::new(Domain::All).order("partner_id.email");
    // kim@ is before z, but nobody may see that.
    assert_eq!(
        shop.db
            .run(&clerk, |tx| tx.page("shop.order", &by))
            .unwrap(),
        vec![two, one]
    );
}

#[test]
fn a_form_opens_although_a_line_is_hidden() {
    let mut shop = open(with_hidden_kim()).unwrap();
    let (kim, lee) = (shop.kim, shop.lee);
    let tag = shop
        .run(|tx| {
            tx.create(
                "shop.tag",
                vals! { "name" => "t", "partner_ids" => vec![kim, lee] },
            )
        })
        .unwrap();
    let clerk = guest(&mut shop, &["shop.clerk"]);
    let db = &mut shop.db;
    let step = db
        .run(&clerk, |tx| {
            tx.draft(
                "shop.tag",
                Some(tag),
                vals! {},
                vals! { "partner_ids" => Vec::<i64>::new() },
                &["partner_ids", "partner_ids.name"],
            )
        })
        .unwrap();
    assert!(step.lines["partner_ids"].is_empty());
    assert_eq!(step.values["partner_ids"], Value::Refs(vec![]));
    let seen = db
        .run(&clerk, |tx| tx.int("shop.tag", tag, "write_seq"))
        .unwrap();
    db.run(&clerk, |tx| {
        tx.save("shop.tag", Some(tag), seen, step.edits)
    })
    .unwrap();
    // The one they could not see is still there.
    assert_eq!(
        shop.run(|tx| tx.links("shop.tag", tag, "partner_ids"))
            .unwrap(),
        vec![kim]
    );
    shop.run(|tx| tx.set("shop.tag", tag, "partner_ids", vec![kim, lee]))
        .unwrap();
    shop.db
        .run(&clerk, |tx| {
            tx.set("shop.tag", tag, "partner_ids", vec![Cmd::Clear])
        })
        .unwrap();
    assert_eq!(
        shop.run(|tx| tx.links("shop.tag", tag, "partner_ids"))
            .unwrap(),
        vec![kim]
    );
    shop.run(|tx| tx.set("shop.tag", tag, "partner_ids", vec![Cmd::Clear]))
        .unwrap();
    assert!(
        shop.run(|tx| tx.links("shop.tag", tag, "partner_ids"))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn hidden_links_stay_in_a_list_that_a_user_writes() {
    let mut b = builder().unwrap();
    b.extend("shop.tag")
        .restrict("r", field("name").ne("비밀"))
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let kim = shop.kim;
    let (secret, one, two) = shop
        .run(|tx| {
            Ok((
                tx.create("shop.tag", vals! { "name" => "비밀" })?,
                tx.create("shop.tag", vals! { "name" => "하나" })?,
                tx.create("shop.tag", vals! { "name" => "둘" })?,
            ))
        })
        .unwrap();
    shop.run(|tx| tx.set("shop.partner", kim, "tag_ids", vec![secret, one]))
        .unwrap();
    let clerk = guest(&mut shop, &["shop.clerk"]);
    let tags = |shop: &mut Shop| {
        shop.run(|tx| tx.links("shop.partner", kim, "tag_ids"))
            .unwrap()
    };
    // As a list, as commands, and by way of a form.
    shop.db
        .run(&clerk, |tx| {
            tx.set("shop.partner", kim, "tag_ids", vec![two])
        })
        .unwrap();
    assert_eq!(tags(&mut shop), vec![secret, two]);
    shop.db
        .run(&clerk, |tx| {
            tx.set("shop.partner", kim, "tag_ids", vec![Cmd::Set(vec![one])])
        })
        .unwrap();
    assert_eq!(tags(&mut shop), vec![secret, one]);
    let step = shop
        .db
        .run(&clerk, |tx| {
            tx.draft(
                "shop.partner",
                Some(kim),
                vals! {},
                vals! { "tag_ids" => vec![one, two] },
                &["tag_ids"],
            )
        })
        .unwrap();
    assert_eq!(step.values["tag_ids"], Value::Refs(vec![one, two]));
    let seen = shop
        .run(|tx| tx.int("shop.partner", kim, "write_seq"))
        .unwrap();
    shop.db
        .run(&clerk, |tx| {
            tx.save("shop.partner", Some(kim), seen, step.edits)
        })
        .unwrap();
    assert_eq!(tags(&mut shop), vec![secret, one, two]);
    // They can't guess the hidden one.
    assert!(
        refused(shop.db.run(&clerk, |tx| tx.set(
            "shop.partner",
            shop.lee,
            "tag_ids",
            vec![secret]
        )))
        .starts_with("access:")
    );
}

#[test]
fn the_groups_of_a_related_field_count_in_searches_too() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .field(
            "secret_mail",
            related("이메일", "partner_id.email").groups(&["shop.manager"]),
        )
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let clerk = Ctx::user(shop.user("clerk", &["shop.clerk"]).unwrap());
    let db = &mut shop.db;
    assert!(
        refused(db.run(&clerk, |tx| {
            tx.search("shop.order", field("secret_mail").contains("kim"))
        }))
        .starts_with("access:")
    );
    assert!(
        refused(db.run(&clerk, |tx| {
            tx.page("shop.order", &Query::new(Domain::All).order("secret_mail"))
        }))
        .starts_with("access:")
    );
    assert!(
        refused(db.run(&clerk, |tx| tx.group(
            "shop.order",
            Domain::All,
            &["secret_mail"],
            &[]
        )))
        .starts_with("access:")
    );
}

#[test]
fn lines_need_their_own_rights() {
    let mut b = builder().unwrap();
    // Only what is cheap may be ordered by a clerk, and a line of a tea can't be deleted or changed.
    b.extend("shop.line")
        .restrict("c", field("price").lt(5000))
        .restrict("ud", field("product_id.name").ne("녹차"))
        .done()
        .unwrap();
    b.extend("shop.partner")
        .restrict("u", field("name").ne("김가네"))
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let (kim, tea, cup) = (shop.kim, shop.tea, shop.cup);
    let id = shop.order(&[(tea, 1), (cup, 1)]).unwrap();
    let other = shop.order(&[(tea, 1)]).unwrap();
    let lines = shop
        .run(|tx| tx.links("shop.order", id, "line_ids"))
        .unwrap();
    let theirs = shop
        .run(|tx| Ok(tx.links("shop.order", other, "line_ids")?[0]))
        .unwrap();
    let clerk = guest(&mut shop, &["shop.clerk"]);
    let before = shop.dump().unwrap();
    let tries: Vec<(&str, Vals)> = vec![
        ("create", vals! { "line_ids" => vec![line(cup, 1)] }),
        (
            "create cheap, then dear",
            vals! { "line_ids" => vec![line(tea, 1), line(cup, 1)] },
        ),
        (
            "update",
            vals! { "line_ids" => vec![Cmd::Update(lines[0], vals! { "quantity" => 2 })] },
        ),
        (
            "update into",
            vals! { "line_ids" => vec![Cmd::Update(lines[1], vals! { "product_id" => tea })] },
        ),
        (
            "delete",
            vals! { "line_ids" => vec![Cmd::Delete(lines[0])] },
        ),
        (
            "unlink",
            vals! { "line_ids" => vec![Cmd::Unlink(lines[0])] },
        ),
        ("clear", vals! { "line_ids" => vec![Cmd::Clear] }),
        (
            "set",
            vals! { "line_ids" => vec![Cmd::Set(vec![lines[1]])] },
        ),
        ("steal", vals! { "line_ids" => vec![Cmd::Link(theirs)] }),
        ("related", vals! { "partner_email" => "x" }),
    ];
    for (name, vals) in tries {
        let result = shop
            .db
            .run(&clerk, |tx| tx.write("shop.order", &[id], vals.clone()));
        assert!(refused(result).starts_with("access:"), "{name}");
        assert_eq!(shop.dump().unwrap(), before, "{name}");
    }
    assert!(
        refused(shop.db.run(&clerk, |tx| {
            tx.create("shop.order", order(kim, &[(cup, 1)]))
        }))
        .starts_with("access:")
    );
    assert!(
        refused(
            shop.db
                .run(&clerk, |tx| tx.copy("shop.order", id, vals! {}))
        )
        .starts_with("access:")
    );
    shop.db
        .run(&clerk, |tx| {
            tx.create("shop.order", order(kim, &[(tea, 1)]))
        })
        .unwrap();
}

#[test]
fn a_hidden_default_does_not_break_a_form() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .field(
            "margin",
            decimal("마진").default(7).groups(&["shop.manager"]),
        )
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let kim = shop.kim;
    let clerk = Ctx::user(shop.user("clerk", &["shop.clerk"]).unwrap());
    let step = shop
        .db
        .run(&clerk, |tx| {
            tx.draft(
                "shop.order",
                None,
                vals! {},
                vals! { "partner_id" => kim },
                &["note"],
            )
        })
        .unwrap();
    assert!(!step.edits.has("margin"), "it is hidden");
    shop.db
        .run(&clerk, |tx| {
            tx.draft(
                "shop.order",
                None,
                step.edits.clone(),
                vals! { "note" => "a" },
                &["note"],
            )
        })
        .unwrap();
    shop.db
        .run(&clerk, |tx| tx.save("shop.order", None, 0, step.edits))
        .unwrap();
}

#[test]
fn a_screen_can_ask_what_to_leave_out() {
    let mut shop = Shop::new().unwrap();
    let clerk = guest(&mut shop, &["shop.clerk"]);
    let asked = |tx: &mut Tx| {
        Ok((
            tx.may_see("shop.partner", "limit")?,
            tx.may_see("shop.order", "partner_id.limit")?,
            tx.may_see("shop.order", "partner_id.name")?,
        ))
    };
    assert_eq!(shop.db.run(&clerk, asked), Ok((false, false, true)));
    assert_eq!(shop.run(asked), Ok((true, true, true)));
    assert!(
        refused(shop.run(|tx| tx.may_see("shop.order", "partner_id.nope"))).starts_with("bug:")
    );
}

#[test]
fn why_something_can_not_be_deleted_tells_nothing_of_a_hidden_record() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .restrict("r", field("note").is_empty())
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    let id = shop.order(&[(tea, 1)]).unwrap();
    let clerk = guest(&mut shop, &["shop.clerk"]);
    let text = refused(shop.db.run(&clerk, |tx| tx.delete("shop.partner", &[kim])));
    assert!(text.contains("S0001"), "{text}");
    shop.run(|tx| tx.set("shop.order", id, "note", "비밀"))
        .unwrap();
    let text = refused(shop.db.run(&clerk, |tx| tx.delete("shop.partner", &[kim])));
    assert_eq!(
        text,
        "invalid: '김가네'은(는) 다른 문서에서 쓰고 있어 삭제할 수 없습니다."
    );
    // The same inside of an action that runs with all rights.
    let text = refused(
        shop.db
            .run(&clerk, |tx| tx.sudo(|tx| tx.delete("shop.partner", &[kim]))),
    );
    assert!(!text.contains("S0001"), "{text}");
    // One that they may read helps them more.
    let open = shop.order(&[(tea, 1)]).unwrap();
    let name = shop.run(|tx| tx.text("shop.order", open, "name")).unwrap();
    let text = refused(shop.db.run(&clerk, |tx| tx.delete("shop.partner", &[kim])));
    assert!(text.contains(&name), "{text}");
}

/// The limit of a partner is for managers. A condition of the program may use it, but nothing else gets easier.
#[test]
fn a_trusted_condition_looks_at_hidden_fields_and_a_user_s_own_does_not() {
    let mut shop = open(with_hidden_kim()).unwrap();
    let (kim, lee, tea) = (shop.kim, shop.lee, shop.tea);
    shop.order(&[(tea, 1)]).unwrap();
    let of_lee = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| {
        tx.set("shop.order", of_lee, "partner_id", lee)?;
        tx.write("shop.partner", &[kim, lee], vals! { "limit" => 500 })
    })
    .unwrap();
    let clerk = guest(&mut shop, &["shop.clerk"]);
    let db = &mut shop.db;
    db.run(&clerk, |tx| {
        let rich = || field("limit").gt(100);
        assert!(refused(tx.count("shop.partner", rich())).starts_with("access:"));
        assert_eq!(tx.search("shop.partner", rich().trusted())?, [lee]);
        assert_eq!(tx.count("shop.partner", rich().trusted().negate())?, 0);
        assert!(tx.matches("shop.partner", lee, &rich().trusted())?);
        // A record that the user may not read stays unknown, on the way as well.
        let order = field("partner_id.limit").gt(100);
        assert_eq!(tx.search("shop.order", order.trusted())?, [of_lee]);
        let through = field("partner_id").any(rich());
        assert_eq!(tx.search("shop.order", through.trusted())?, [of_lee]);
        // What the user adds is still held against their rights.
        let both = Domain::All.trusted().and(rich().trusted()).and(rich());
        assert!(refused(tx.count("shop.partner", both)).starts_with("access:"));
        let groups = tx.group("shop.partner", rich().trusted(), &["name"], &[])?;
        assert_eq!(groups.len(), 1);
        assert_eq!(tx.search("shop.partner", groups[0].domain.clone())?, [lee]);
        Ok(())
    })
    .unwrap();
    shop.run(|tx| {
        // A condition on `active` still brings the archived ones along.
        tx.set("shop.partner", lee, "active", false)?;
        let archived = field("active").eq(false).trusted();
        assert_eq!(tx.search("shop.partner", archived)?, [lee]);
        Ok(())
    })
    .unwrap();
}
