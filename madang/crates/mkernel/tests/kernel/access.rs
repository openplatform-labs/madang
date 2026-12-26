//! Who sees and changes what.

use crate::shop::{Shop, builder, open, order, refused};
use mkernel::*;

fn clerk(shop: &mut Shop) -> Ctx {
    Ctx::user(shop.user("clerk", &["shop.clerk"]).unwrap())
}

#[test]
fn without_a_permit_nothing_is_there() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    let id = shop.order(&[(tea, 1)]).unwrap();
    let guest = Ctx::user(shop.user("guest", &["base.user"]).unwrap());
    let db = &mut shop.db;
    assert!(
        refused(db.run(&guest, |tx| tx.search("shop.order", Domain::All))).starts_with("access:")
    );
    assert!(refused(db.run(&guest, |tx| tx.get("shop.order", id, "note"))).starts_with("access:"));
    assert!(refused(db.run(&guest, |tx| tx.label("shop.partner", kim))).starts_with("access:"));
    assert!(
        refused(db.run(&guest, |tx| tx.group(
            "shop.order",
            Domain::All,
            &[],
            &["total"]
        )))
        .starts_with("access:")
    );
    assert!(
        refused(db.run(&guest, |tx| tx.set("shop.order", id, "note", "?"))).starts_with("access:")
    );
    assert!(
        refused(db.run(&guest, |tx| tx.create("shop.order", order(kim, &[]))))
            .starts_with("access:")
    );
    assert!(refused(db.run(&guest, |tx| tx.delete("shop.order", &[id]))).starts_with("access:"));
    assert!(
        refused(db.run(&guest, |tx| tx.copy("shop.order", id, vals! {}))).starts_with("access:")
    );
    assert!(refused(db.run(&guest, |tx| tx.history("shop.order", id))).starts_with("access:"));
    assert!(refused(db.run(&guest, |tx| tx.dump())).starts_with("access:"));
    let draft = db.run(&guest, |tx| {
        tx.draft("shop.order", None, vals! {}, vals! {}, &["date"])
    });
    assert!(refused(draft).starts_with("access:"));
    db.run(&guest, |tx| {
        assert!(!tx.may("shop.order", Access::Read)?);
        assert!(!tx.may_record("shop.order", id, Access::Read)?);
        // Which is not the same as a permit whose condition nothing meets.
        assert!(tx.may("res.company", Access::Read)?);
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_clerk_sees_the_records_of_their_companies() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    let here = shop.order(&[(tea, 1)]).unwrap();
    let clerk = clerk(&mut shop);
    let (branch, there) = shop
        .run(|tx| {
            let branch = tx.create("res.company", vals! { "name" => "분점" })?;
            let there = tx.create(
                "shop.order",
                order(kim, &[(tea, 1)]).set("company_id", branch),
            )?;
            Ok((branch, there))
        })
        .unwrap();
    shop.db
        .run(&clerk, |tx| {
            assert_eq!(tx.search("shop.order", Domain::All)?, vec![here]);
            assert_eq!(tx.count("shop.order", Domain::All)?, 1);
            assert_eq!(tx.links("shop.partner", kim, "order_ids")?.len(), 2);
            assert!(refused(tx.get("shop.order", there, "note")).starts_with("access:"));
            // Lines follow the access to their order.
            assert_eq!(tx.count("shop.line", Domain::All)?, 1);
            // A record can't be given away either.
            let gone = tx.attempt(|tx| tx.set("shop.order", here, "company_id", branch));
            assert!(refused(gone).starts_with("access:"));
            Ok(())
        })
        .unwrap();
    let not_mine = shop.db.run(&clerk.clone().company(branch), |tx| {
        tx.search("shop.order", Domain::All)
    });
    assert!(refused(not_mine).starts_with("access:"));
    let user = shop
        .run(|tx| tx.find("res.users", field("login").eq("clerk")))
        .unwrap()
        .unwrap();
    shop.run(|tx| {
        tx.write(
            "res.users",
            &[user],
            vals! { "company_ids" => vec![1, branch] },
        )
    })
    .unwrap();
    shop.db
        .run(&clerk.company(branch), |tx| {
            assert_eq!(tx.count("shop.order", Domain::All)?, 2);
            assert_eq!(tx.company(), Some(branch));
            let id = tx.create("shop.order", order(kim, &[(tea, 1)]))?;
            assert_eq!(tx.link("shop.order", id, "company_id")?, Some(branch));
            Ok(())
        })
        .unwrap();
}

#[test]
fn a_restriction_only_takes_away() {
    let mut shop = Shop::new().unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    let clerk = clerk(&mut shop);
    shop.run(|tx| tx.set("shop.order", id, "state", "open"))
        .unwrap();
    // The permit says `d`, the restriction only leaves drafts.
    assert!(
        refused(shop.db.run(&clerk, |tx| tx.delete("shop.order", &[id]))).starts_with("access:")
    );
    shop.run(|tx| tx.set("shop.order", id, "state", "draft"))
        .unwrap();
    shop.db
        .run(&clerk, |tx| tx.delete("shop.order", &[id]))
        .unwrap();
    // A restriction grants nobody anything.
    let mut b = builder().unwrap();
    b.model("shop.secret", "비밀")
        .field("name", text("이름"))
        .restrict("crud", field("name").eq("공개"))
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let clerk = self::clerk(&mut shop);
    shop.run(|tx| tx.create("shop.secret", vals! { "name" => "공개" }))
        .unwrap();
    let seen = shop
        .db
        .run(&clerk, |tx| tx.search("shop.secret", Domain::All));
    assert!(refused(seen).starts_with("access:"));
}

#[test]
fn groups_include_what_they_imply() {
    let mut shop = Shop::new().unwrap();
    let boss = shop.user("boss", &["shop.manager"]).unwrap();
    let clerk = clerk(&mut shop);
    shop.db
        .run(&Ctx::user(boss), |tx| {
            for group in ["shop.manager", "shop.clerk", "base.user"] {
                assert!(tx.has_group(group)?);
            }
            assert!(!tx.has_group("base.system")?);
            Ok(())
        })
        .unwrap();
    // An administrator can switch a rule off, and it stays off.
    shop.run(|tx| {
        let rule = tx.find("ir.access", field("key").eq("shop.partner/shop.clerk/crud"))?;
        tx.set("ir.access", rule.unwrap_or(0), "active", false)
    })
    .unwrap();
    assert!(
        refused(
            shop.db
                .run(&clerk, |tx| tx.search("shop.partner", Domain::All))
        )
        .starts_with("access:")
    );
}

#[test]
fn rules_take_effect_within_a_transaction() {
    let mut shop = Shop::new().unwrap();
    let kim = shop.kim;
    let ctx = clerk(&mut shop);
    shop.db
        .run(&ctx, |tx| {
            assert!(tx.may("shop.partner", Access::Read)?);
            let uid = tx.uid();
            tx.sudo(|tx| tx.set("res.users", uid, "group_ids", Vec::<i64>::new()))?;
            assert!(!tx.may("shop.partner", Access::Read)?);
            assert!(tx.text("shop.partner", kim, "name").is_err());
            Ok(())
        })
        .unwrap();
}

#[test]
fn some_fields_are_for_some_groups() {
    let mut shop = Shop::new().unwrap();
    let kim = shop.kim;
    let clerk = clerk(&mut shop);
    let boss = Ctx::user(shop.user("boss", &["shop.manager"]).unwrap());
    let db = &mut shop.db;
    db.run(&boss, |tx| tx.set("shop.partner", kim, "limit", 500))
        .unwrap();
    assert!(
        refused(db.run(&clerk, |tx| tx.get("shop.partner", kim, "limit"))).starts_with("access:")
    );
    assert!(
        refused(db.run(&clerk, |tx| tx.set("shop.partner", kim, "limit", 1)))
            .starts_with("access:")
    );
    let by_limit = Query::new(Domain::All).order("limit desc");
    assert!(
        refused(db.run(&clerk, |tx| tx.page("shop.partner", &by_limit))).starts_with("access:")
    );
    for (by, sums) in [(vec![], vec!["limit"]), (vec!["limit"], vec![])] {
        let groups = db.run(&clerk, |tx| {
            tx.group("shop.partner", Domain::All, &by, &sums)
        });
        assert!(refused(groups).starts_with("access:"));
    }
    let draft = |tx: &mut Tx| tx.draft("shop.partner", Some(kim), vals! {}, vals! {}, &["limit"]);
    assert!(refused(db.run(&clerk, draft)).starts_with("access:"));
    // Not in the history either, and a copy just leaves it out.
    db.run(&clerk, |tx| {
        assert!(
            tx.history("shop.partner", kim)?
                .iter()
                .all(|entry| entry.kind == "created")
        );
        tx.copy("shop.partner", kim, vals! {}).map(|_| ())
    })
    .unwrap();
    db.run(&boss, |tx| {
        assert_eq!(tx.history("shop.partner", kim)?.len(), 2);
        Ok(())
    })
    .unwrap();
    // Nobody at all sees a password hash.
    let admin = Ctx::admin(shop.user("admin", &["base.system"]).unwrap());
    assert!(
        refused(shop.db.run(&admin, |tx| tx.get("res.users", 1, "password")))
            .starts_with("access:")
    );
}

#[test]
fn a_hidden_field_can_not_be_guessed_by_searching() {
    let mut shop = Shop::new().unwrap();
    let clerk = clerk(&mut shop);
    let rich = field("limit").gt(100);
    let nested = field("partner_id.limit").gt(100);
    let inside = field("order_ids").any(field("partner_id").any(rich.clone()));
    let db = &mut shop.db;
    assert!(
        refused(db.run(&clerk, |tx| tx.search("shop.partner", rich.clone())))
            .starts_with("access:")
    );
    assert!(
        refused(db.run(&clerk, |tx| tx.count("shop.order", nested.clone()))).starts_with("access:")
    );
    assert!(
        refused(db.run(&clerk, |tx| tx.search("shop.partner", inside.clone())))
            .starts_with("access:")
    );
}

#[test]
fn a_link_can_only_choose_what_the_user_sees() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    let id = shop.order(&[(tea, 1)]).unwrap();
    let clerk = clerk(&mut shop);
    let foreign = shop
        .run(|tx| {
            let branch = tx.create("res.company", vals! { "name" => "분점" })?;
            tx.create(
                "shop.partner",
                vals! { "name" => "남", "company_id" => branch },
            )
        })
        .unwrap();
    let chosen = shop.db.run(&clerk, |tx| {
        tx.set("shop.partner", kim, "parent_id", foreign)
    });
    assert!(refused(chosen).starts_with("access:"));
    let created = shop.db.run(&clerk, |tx| {
        tx.create(
            "shop.partner",
            vals! { "name" => "아래", "parent_id" => foreign },
        )
    });
    assert!(refused(created).starts_with("access:"));
    // The name behind a link that is there already may be shown.
    shop.run(|tx| tx.set("shop.partner", foreign, "company_id", None::<i64>))
        .unwrap();
    shop.run(|tx| tx.set("shop.order", id, "partner_id", foreign))
        .unwrap();
    let branch = shop
        .run(|tx| tx.find("res.company", field("name").eq("분점")))
        .unwrap();
    shop.run(|tx| tx.set("shop.partner", foreign, "company_id", branch))
        .unwrap_err();
    shop.db
        .run(&clerk, |tx| {
            assert_eq!(tx.link_label("shop.order", id, "partner_id")?, "남");
            Ok(())
        })
        .unwrap();
}

#[test]
fn a_document_is_no_way_to_other_records() {
    let mut shop = Shop::new().unwrap();
    let tea = shop.tea;
    let mine = shop.order(&[(tea, 1)]).unwrap();
    let other = shop.order(&[(tea, 1)]).unwrap();
    let line = shop
        .run(|tx| Ok(tx.links("shop.order", other, "line_ids")?[0]))
        .unwrap();
    for command in [
        Cmd::Update(line, vals! { "quantity" => 0 }),
        Cmd::Delete(line),
        Cmd::Unlink(line),
    ] {
        let result =
            shop.run(|tx| tx.write("shop.order", &[mine], vals! { "line_ids" => vec![command] }));
        assert!(refused(result).starts_with("not found:"));
    }
}

#[test]
fn a_form_can_not_set_what_is_readonly() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    let id = shop.order(&[(tea, 1)]).unwrap();
    let seen = shop
        .run(|tx| tx.int("shop.order", id, "write_seq"))
        .unwrap();
    for (name, value) in [
        ("state", Value::from("done")),
        ("total", 1.into()),
        ("write_uid", 1.into()),
        ("id", 9.into()),
    ] {
        let vals = vals! { name => value };
        let result = shop.run(|tx| tx.save("shop.order", Some(id), seen, vals));
        assert!(refused(result).starts_with("access:"), "{name}");
    }
    let inside =
        vals! { "partner_id" => kim, "line_ids" => vec![Cmd::Create(vals! { "subtotal" => 1 })] };
    assert!(refused(shop.run(|tx| tx.save("shop.order", None, 0, inside))).starts_with("access:"));
    // Code is not a form, but it can't set a computed value either.
    shop.run(|tx| tx.set("shop.order", id, "state", "open"))
        .unwrap();
    assert!(refused(shop.run(|tx| tx.set("shop.order", id, "total", 1))).starts_with("bug:"));
}

#[test]
fn extending_a_record_needs_the_right_to_it() {
    let mut b = builder().unwrap();
    b.group("shop.cards", "카드 담당", &["base.user"]);
    b.extend("shop.member")
        .permit("shop.cards", "cru", Domain::All)
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let id = shop
        .run(|tx| tx.create("shop.member", vals! { "name" => "최", "card" => "1" }))
        .unwrap();
    let cards = Ctx::user(shop.user("cards", &["shop.cards"]).unwrap());
    let clerk = clerk(&mut shop);
    assert!(
        refused(shop.db.run(&cards, |tx| tx.text("shop.member", id, "card")))
            .starts_with("access:")
    );
    assert_eq!(
        shop.db
            .run(&clerk, |tx| tx.text("shop.member", id, "name"))
            .unwrap(),
        "최"
    );
}

#[test]
fn an_unknown_or_disabled_user_gets_nowhere() {
    let mut shop = Shop::new().unwrap();
    let uid = shop.user("clerk", &["shop.clerk"]).unwrap();
    assert!(refused(shop.db.run(&Ctx::user(777), |_| Ok(()))).starts_with("access:"));
    shop.run(|tx| tx.set("res.users", uid, "active", false))
        .unwrap();
    assert!(refused(shop.db.run(&Ctx::user(uid), |_| Ok(()))).starts_with("access:"));
}

#[test]
fn a_record_has_to_fit_the_rules_before_and_after() {
    let mut b = builder().unwrap();
    b.model("shop.memo", "메모")
        .field("name", text("내용"))
        .field("is_open", boolean("열림").default(true))
        .permit("shop.clerk", "cru", field("is_open").eq(true))
        .permit("shop.clerk", "r", Domain::All)
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let clerk = clerk(&mut shop);
    let closed = shop
        .run(|tx| tx.create("shop.memo", vals! { "is_open" => false }))
        .unwrap();
    let db = &mut shop.db;
    let made = db.run(&clerk, |tx| {
        tx.create("shop.memo", vals! { "is_open" => false })
    });
    assert!(refused(made).starts_with("access:"));
    let id = db
        .run(&clerk, |tx| tx.create("shop.memo", vals! {}))
        .unwrap();
    db.run(&clerk, |tx| tx.set("shop.memo", id, "name", "그대로"))
        .unwrap();
    // Neither may it leave what they may change, nor come into it.
    assert!(
        refused(db.run(&clerk, |tx| tx.set("shop.memo", id, "is_open", false)))
            .starts_with("access:")
    );
    assert!(
        refused(db.run(&clerk, |tx| tx.set("shop.memo", closed, "is_open", true)))
            .starts_with("access:")
    );
    assert_eq!(
        db.run(&clerk, |tx| tx
            .count("shop.memo", field("is_open").eq(true)))
            .unwrap(),
        1
    );
}

#[test]
fn users_can_not_promote_themselves() {
    let mut shop = Shop::new().unwrap();
    let clerk = clerk(&mut shop);
    shop.db
        .run(&clerk, |tx| {
            let uid = tx.uid();
            let system = tx.search("res.groups", field("code").eq("base.system"))?;
            let tries = [
                tx.attempt(|tx| {
                    tx.write("res.users", &[uid], vals! { "group_ids" => system.clone() })
                }),
                tx.attempt(|tx| {
                    tx.write(
                        "res.groups",
                        &system,
                        vals! { "implied_ids" => system.clone() },
                    )
                }),
                tx.attempt(|tx| {
                    tx.create(
                        "ir.access",
                        vals! { "model" => "res.users", "can_update" => true },
                    )
                    .map(|_| ())
                }),
                tx.attempt(|tx| tx.search("ir.sequence", Domain::All).map(|_| ())),
                tx.attempt(|tx| tx.search("ir.setting", Domain::All).map(|_| ())),
                tx.attempt(|tx| tx.search("mail.log", Domain::All).map(|_| ())),
            ];
            for result in tries {
                assert!(refused(result).starts_with("access:"));
            }
            Ok(())
        })
        .unwrap();
}

#[test]
fn hidden_lines_are_hidden_in_a_draft() {
    let mut b = builder().unwrap();
    let hidden = one2many("주문", "shop.order", "partner_id").groups(&["shop.manager"]);
    b.extend("shop.partner")
        .field("hidden_ids", hidden)
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    shop.order(&[(tea, 1)]).unwrap();
    let clerk = clerk(&mut shop);
    let boss = Ctx::user(shop.user("boss", &["shop.manager"]).unwrap());
    let draft = |tx: &mut Tx| {
        tx.draft(
            "shop.partner",
            Some(kim),
            vals! {},
            vals! {},
            &["hidden_ids.total"],
        )
    };
    assert_eq!(
        shop.db.run(&boss, draft).unwrap().lines["hidden_ids"].len(),
        1
    );
    assert!(refused(shop.db.run(&clerk, draft)).starts_with("access:"));
}

/// The right to a line comes from its document. A clerk who has not chosen one yet lacks a document and no right.
#[test]
fn an_empty_link_is_named_before_the_right_that_follows_from_it() {
    let mut shop = Shop::new().unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    let clerk = clerk(&mut shop);
    let db = &mut shop.db;
    let line = vals! { "product_id" => tea };
    let empty = refused(db.run(&clerk, |tx| tx.create("shop.line", line.clone())));
    assert!(empty.starts_with("invalid:"), "{empty}");
    assert!(empty.ends_with(": 주문"), "{empty}");
    // What is filled in and foreign is still a matter of rights.
    db.run(&Ctx::system(), |tx| {
        let branch = tx.create("res.company", vals! { "name" => "분점" })?;
        tx.set("shop.order", id, "company_id", branch)
    })
    .unwrap();
    let mut foreign = line;
    foreign.put("order_id", id);
    let refusal = shop
        .db
        .run(&clerk, |tx| tx.create("shop.line", foreign.clone()));
    assert!(refused(refusal).starts_with("access:"));
}

#[test]
fn an_administrator_is_one_only_at_the_administration() {
    let mut shop = Shop::new().unwrap();
    let kim = shop.kim;
    let both = shop.user("both", &["base.system", "shop.manager"]).unwrap();
    let boss = shop.user("boss", &["shop.manager"]).unwrap();
    let db = &mut shop.db;
    db.run(&Ctx::user(both), |tx| {
        assert!(!tx.has_group("base.system")?);
        assert!(tx.has_group("shop.manager")? && tx.has_group("base.user")?);
        assert!(!tx.may("ir.access", Access::Read)?);
        assert!(!tx.may("res.users", Access::Update)?);
        // Who may enter the administration is a fact, whoever asks.
        assert!(tx.is_admin(both)? && !tx.is_admin(boss)?);
        tx.get("shop.partner", kim, "limit").map(|_| ())
    })
    .unwrap();
    db.run(&Ctx::admin(both), |tx| {
        assert!(tx.has_group("base.system")? && tx.has_group("base.user")?);
        assert!(!tx.has_group("shop.manager")? && !tx.has_group("shop.clerk")?);
        assert!(tx.may("ir.access", Access::Update)?);
        assert!(!tx.may("shop.partner", Access::Read)?);
        assert!(!tx.may_see("shop.partner", "limit")?);
        Ok(())
    })
    .unwrap();
    assert!(refused(db.run(&Ctx::admin(boss), |_| Ok(()))).starts_with("access:"));
}

/// An administrator may have put the group into another one, or another one into the group.
#[test]
fn groups_within_groups_do_not_lead_around_the_channel() {
    let mut shop = Shop::new().unwrap();
    let boss = shop.user("boss", &["shop.manager"]).unwrap();
    let root = shop.user("root", &["base.system"]).unwrap();
    shop.run(|tx| {
        let system = tx.xid("group/base.system")?;
        let manager = tx.xid("group/shop.manager")?;
        tx.set(
            "res.groups",
            manager,
            "implied_ids",
            vec![Cmd::Link(system)],
        )?;
        tx.set(
            "res.groups",
            system,
            "implied_ids",
            vec![Cmd::Link(manager)],
        )
    })
    .unwrap();
    for user in [boss, root] {
        shop.db
            .run(&Ctx::user(user), |tx| {
                assert!(!tx.has_group("base.system")? && tx.has_group("shop.manager")?);
                assert!(!tx.may("ir.access", Access::Read)?);
                Ok(())
            })
            .unwrap();
        shop.db
            .run(&Ctx::admin(user), |tx| {
                assert!(tx.has_group("base.system")? && !tx.has_group("shop.manager")?);
                assert!(!tx.may("shop.partner", Access::Read)?);
                Ok(())
            })
            .unwrap();
    }
}
