//! Rules that hold when a transaction ends.

use crate::shop::{Shop, builder, dec, line, open, order, refused};
use mbase::{Error, Res};
use mkernel::*;

#[test]
fn required_fields_are_named() {
    let mut shop = Shop::new().unwrap();
    let text = refused(shop.run(|tx| tx.create("shop.line", vals! {})));
    assert!(text.contains("주문, 상품"), "{text}");
    let blank = refused(shop.run(|tx| tx.create("shop.partner", vals! { "name" => "" })));
    assert!(blank.starts_with("invalid:"));
    // Only the end of the transaction counts.
    shop.run(|tx| {
        let id = tx.create("shop.partner", vals! {})?;
        tx.set("shop.partner", id, "name", "늦게")
    })
    .unwrap();
}

#[test]
fn unique_values() {
    let mut b = builder().unwrap();
    b.extend("shop.partner")
        .unique_when(
            &["email"],
            field("active").eq(true),
            "이미 있는 이메일입니다.",
        )
        .done()
        .unwrap();
    b.extend("shop.product")
        .unique(&["name", "company_id"], "이미 있는 상품입니다.")
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let (kim, lee) = (shop.kim, shop.lee);
    let same = vals! { "email" => "kim@example.com" };
    let twice = "invalid: 이미 있는 이메일입니다.";
    assert_eq!(
        refused(shop.run(|tx| tx.write("shop.partner", &[lee], same.clone()))),
        twice
    );
    shop.run(|tx| tx.write("shop.partner", &[lee], same.clone().set("active", false)))
        .unwrap();
    // It counts again as soon as the condition holds again.
    assert_eq!(
        refused(shop.run(|tx| tx.set("shop.partner", lee, "active", true))),
        twice
    );
    // Two values may change places, and texts that are empty don't clash.
    shop.run(|tx| {
        tx.write(
            "shop.partner",
            &[lee],
            vals! { "email" => "lee@example.com", "active" => true },
        )?;
        tx.set("shop.partner", lee, "email", "kim@example.com")?;
        tx.set("shop.partner", kim, "email", "lee@example.com")?;
        tx.create("shop.partner", vals! { "name" => "a" })?;
        tx.create("shop.partner", vals! { "name" => "b" })
    })
    .unwrap();
    // An empty company is a company like any other here.
    let won = shop.won;
    let tea = vals! { "name" => "녹차", "currency_id" => won };
    assert!(refused(shop.run(|tx| tx.create("shop.product", tea.clone()))).starts_with("invalid:"));
    shop.run(|tx| tx.create("shop.product", tea.clone().set("company_id", 1)))
        .unwrap();
}

#[test]
fn records_of_other_companies_do_not_mix() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    let id = shop.order(&[(tea, 1)]).unwrap();
    let branch = shop
        .run(|tx| tx.create("res.company", vals! { "name" => "분점" }))
        .unwrap();
    // Whichever side changes: the partner, the order, or the product by way of the line.
    let text = refused(shop.run(|tx| tx.set("shop.partner", kim, "company_id", branch)));
    assert!(text.contains("다른 회사"), "{text}");
    shop.run(|tx| tx.set("shop.partner", kim, "company_id", 1))
        .unwrap();
    assert!(
        refused(shop.run(|tx| tx.set("shop.order", id, "company_id", branch)))
            .contains("다른 회사")
    );
    assert!(
        refused(shop.run(|tx| tx.set("shop.product", tea, "company_id", branch)))
            .contains("다른 회사")
    );
    shop.run(|tx| {
        tx.set("shop.product", tea, "company_id", branch)?;
        tx.set("shop.partner", kim, "company_id", branch)?;
        tx.set("shop.order", id, "company_id", branch)
    })
    .unwrap();
    shop.db.audit().unwrap();
}

#[test]
fn only_what_is_on_offer_can_be_chosen() {
    let mut shop = Shop::new().unwrap();
    let (tea, cup) = (shop.tea, shop.cup);
    let id = shop.order(&[(tea, 1)]).unwrap();
    // A product that is archived later stays where it is.
    shop.run(|tx| tx.write("shop.product", &[tea, cup], vals! { "active" => false }))
        .unwrap();
    shop.run(|tx| tx.set("shop.order", id, "note", "그대로"))
        .unwrap();
    let text = refused(shop.order(&[(cup, 1)]));
    assert!(text.contains("'찻잔'"), "{text}");
    shop.db.audit().unwrap();
}

#[test]
fn a_change_to_a_line_checks_its_document() {
    let mut shop = Shop::new().unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| tx.set("shop.order", id, "state", "open"))
        .unwrap();
    let lines = shop
        .run(|tx| tx.links("shop.order", id, "line_ids"))
        .unwrap();
    let text = refused(shop.run(|tx| tx.delete("shop.line", &lines)));
    assert!(text.starts_with("invalid: 품목이 없는"), "{text}");
    let other = shop.order(&[]).unwrap();
    assert!(
        refused(shop.run(|tx| tx.set("shop.line", lines[0], "order_id", other)))
            .starts_with("invalid:")
    );
    shop.run(|tx| {
        tx.delete("shop.line", &lines)?;
        tx.write(
            "shop.order",
            &[id],
            vals! { "line_ids" => vec![line(tea, 2)] },
        )
    })
    .unwrap();
}

fn small(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.dec("shop.partner", *id, "biggest")? > dec(20_000) {
            return Err(Error::Invalid("너무 큽니다.".to_string()));
        }
    }
    Ok(())
}

fn biggest(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut most = dec(0);
        for order in tx.links("shop.partner", *id, "order_ids")? {
            most = most.max(tx.dec("shop.order", order, "total")?);
        }
        tx.assign("shop.partner", *id, "biggest", most)?;
    }
    Ok(())
}

#[test]
fn a_check_can_depend_on_a_value_that_is_not_stored() {
    let mut b = builder().unwrap();
    b.extend("shop.partner")
        .field(
            "biggest",
            decimal("가장 큰 주문").compute(biggest, &["order_ids.total"]),
        )
        .constraint(&["biggest"], small)
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    let line = shop
        .run(|tx| Ok(tx.links("shop.order", id, "line_ids")?[0]))
        .unwrap();
    assert_eq!(
        refused(shop.run(|tx| tx.set("shop.line", line, "quantity", 100))),
        "invalid: 너무 큽니다."
    );
}

#[test]
fn a_tree_has_no_circles() {
    let mut shop = Shop::new().unwrap();
    let kim = shop.kim;
    shop.run(|tx| {
        let one = tx.create("shop.partner", vals! { "name" => "1", "parent_id" => kim })?;
        let two = tx.create("shop.partner", vals! { "name" => "2", "parent_id" => one })?;
        for below in [kim, one, two] {
            let result = tx.attempt(|tx| tx.set("shop.partner", kim, "parent_id", below));
            assert!(refused(result).starts_with("invalid:"));
        }
        Ok(())
    })
    .unwrap();
}

#[test]
fn values_have_to_fit_their_field() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    let id = shop.order(&[(tea, 1)]).unwrap();
    let mut write = |vals: Vals| refused(shop.run(|tx| tx.write("shop.order", &[id], vals)));
    assert!(write(vals! { "state" => "lost" }).contains("'상태'"));
    assert!(write(vals! { "date" => "2026-01-01" }).starts_with("bug:"));
    assert!(write(vals! { "nothing" => 1 }).starts_with("bug:"));
    assert!(write(vals! { "partner_id" => 999 }).starts_with("not found:"));
    assert!(write(vals! { "note" => vec![Cmd::Clear] }).starts_with("bug:"));
    let huge = order(kim, &[]).set(
        "line_ids",
        vec![Cmd::Create(
            vals! { "product_id" => tea, "quantity" => i64::MAX },
        )],
    );
    assert_eq!(
        refused(shop.run(|tx| tx.create("shop.order", huge))),
        "overflow"
    );
}

#[test]
fn a_unique_condition_follows_its_path() {
    let mut b = builder().unwrap();
    b.extend("shop.line")
        .unique_when(
            &["product_id"],
            field("order_id.state").eq("open"),
            "한 번만",
        )
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let tea = shop.tea;
    let one = shop.order(&[(tea, 1)]).unwrap();
    let two = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| tx.set("shop.order", one, "state", "open"))
        .unwrap();
    let result = shop.run(|tx| tx.set("shop.order", two, "state", "open"));
    assert!(refused(result).contains("한 번만"));
}

#[test]
fn another_company_is_refused_on_every_way() {
    let mut shop = Shop::new().unwrap();
    let (won, kim, tea) = (shop.won, shop.kim, shop.tea);
    let branch = shop
        .run(|tx| tx.create("res.company", vals! { "name" => "분점" }))
        .unwrap();
    let (far, near) = shop
        .run(|tx| {
            Ok((
                tx.create(
                    "shop.product",
                    vals! { "name" => "먼", "currency_id" => won, "company_id" => branch },
                )?,
                tx.create(
                    "shop.product",
                    vals! { "name" => "가까운", "currency_id" => won, "company_id" => 1 },
                )?,
            ))
        })
        .unwrap();
    let id = shop.order(&[(near, 1), (tea, 1)]).unwrap();
    let first = shop
        .run(|tx| Ok(tx.links("shop.order", id, "line_ids")?[0]))
        .unwrap();
    let there = shop
        .run(|tx| {
            tx.create(
                "shop.order",
                order(kim, &[(far, 1)]).set("company_id", branch),
            )
        })
        .unwrap();
    let before = shop.dump().unwrap();
    let tries: Vec<(&str, Res<()>)> = vec![
        (
            "line",
            shop.run(|tx| tx.set("shop.line", first, "product_id", far)),
        ),
        (
            "command",
            shop.run(|tx| {
                tx.write(
                    "shop.order",
                    &[id],
                    vals! { "line_ids" => vec![Cmd::Update(first, vals! { "product_id" => far })] },
                )
            }),
        ),
        (
            "new line",
            shop.run(|tx| {
                tx.write(
                    "shop.order",
                    &[id],
                    vals! { "line_ids" => vec![line(far, 1)] },
                )
            }),
        ),
        (
            "order",
            shop.run(|tx| tx.set("shop.order", id, "company_id", branch)),
        ),
        (
            "product",
            shop.run(|tx| tx.set("shop.product", near, "company_id", branch)),
        ),
        (
            "moved line",
            shop.run(|tx| tx.set("shop.line", first, "order_id", there)),
        ),
        (
            "partner",
            shop.run(|tx| tx.set("shop.partner", kim, "company_id", 1)),
        ),
        (
            "copy",
            shop.run(|tx| {
                tx.copy("shop.order", id, vals! { "company_id" => branch })
                    .map(|_| ())
            }),
        ),
        (
            "stolen line",
            shop.run(|tx| {
                let l = tx.links("shop.order", there, "line_ids")?[0];
                tx.write(
                    "shop.order",
                    &[id],
                    vals! { "line_ids" => vec![Cmd::Link(l)] },
                )
            }),
        ),
    ];
    for (name, result) in tries {
        let text = refused(result);
        assert!(text.contains("다른 회사"), "{name}: {text}");
    }
    assert_eq!(shop.dump().unwrap(), before);
}

#[test]
fn unique_values_that_change_places() {
    let mut shop = Shop::new().unwrap();
    let ids = shop
        .run(|tx| {
            tx.create_many(
                "shop.member",
                vec![
                    vals! { "name" => "a", "card" => "1" },
                    vals! { "name" => "b", "card" => "2" },
                ],
            )
        })
        .unwrap();
    shop.run(|tx| {
        tx.set("shop.member", ids[0], "card", "2")?;
        tx.set("shop.member", ids[1], "card", "1")
    })
    .unwrap();
    // In an attempt the clash shows at once and is gone after.
    shop.run(|tx| {
        assert!(
            refused(tx.attempt(|tx| tx.set("shop.member", ids[0], "card", "1")))
                .contains("이미 있는")
        );
        assert!(
            refused(
                tx.attempt(|tx| tx.create("shop.member", vals! { "name" => "c", "card" => "1" }))
            )
            .contains("이미 있는")
        );
        // Delete and give the card to someone else.
        tx.delete("shop.member", &[ids[1]])?;
        let next = tx.create("shop.member", vals! { "name" => "c", "card" => "1" })?;
        assert_eq!(tx.search("shop.member", field("card").eq("1"))?, vec![next]);
        Ok(())
    })
    .unwrap();
    assert!(
        refused(shop.run(|tx| tx.set("shop.member", ids[0], "card", "1"))).contains("이미 있는")
    );
    shop.run(|tx| tx.set("shop.member", ids[0], "card", "7"))
        .unwrap();
    shop.db.audit().unwrap();
}

/// Teams choose stores of their company that are in use. Some stores are secret.
fn with_teams() -> Shop {
    let mut b = builder().unwrap();
    b.model("way.store", "창고")
        .field("name", text("이름").required())
        .field("company_id", many2one("회사", "res.company"))
        .field("is_open", boolean("사용"))
        .field("is_secret", boolean("비공개"))
        .permit("base.user", "r", field("is_secret").eq(false))
        .done()
        .unwrap();
    let stores = many2many("창고", "way.store")
        .check_company()
        .limit_to(field("is_open").eq(true));
    let main = many2one("본 창고", "way.store")
        .check_company()
        .limit_to(field("is_open").eq(true));
    b.model("way.team", "팀")
        .field("name", text("이름").required())
        .field("company_id", many2one("회사", "res.company").required())
        .field("store_ids", stores)
        .field("store_id", main)
        .field("is_hidden", boolean("숨김"))
        .permit("base.user", "crud", field("is_hidden").eq(false))
        .done()
        .unwrap();
    open(b).unwrap()
}

#[test]
fn a_refused_link_is_named_only_to_who_may_read_it() {
    let mut shop = with_teams();
    let someone = Ctx::user(shop.user("someone", &["base.user"]).unwrap());
    let branch = shop
        .run(|tx| tx.create("res.company", vals! { "name" => "분점" }))
        .unwrap();
    let mut store = |name: &str, company: i64, is_open: bool, is_secret: bool| {
        let vals = vals! {
            "name" => name, "company_id" => company, "is_open" => is_open, "is_secret" => is_secret,
        };
        shop.run(|tx| tx.create("way.store", vals)).unwrap()
    };
    let far = store("먼 창고", branch, true, false);
    let far_secret = store("비밀 먼 창고", branch, true, true);
    let shut = store("닫은 창고", 1, false, false);
    let shut_secret = store("비밀 닫은 창고", 1, false, true);
    let team = shop
        .run(|tx| tx.create("way.team", vals! { "name" => "가", "company_id" => 1 }))
        .unwrap();
    // The user presses a button that works with more rights than they have.
    let db = &mut shop.db;
    let mut link = |path: &str, store: i64, is_hidden: bool| {
        let value = if path == "store_ids" {
            Value::Refs(vec![store])
        } else {
            Value::Ref(store)
        };
        let vals = vals! { path => value, "is_hidden" => is_hidden };
        refused(db.run(&someone, |tx| {
            tx.sudo(|tx| tx.write("way.team", &[team], vals))
        }))
    };
    let cases = [
        (
            "store_ids",
            far,
            "'창고'의 '먼 창고'은(는) 다른 회사의 것입니다.",
        ),
        (
            "store_ids",
            far_secret,
            "'창고'에 다른 회사의 것이 있습니다.",
        ),
        (
            "store_ids",
            shut,
            "'창고'의 '닫은 창고'은(는) 여기에서 고를 수 없습니다.",
        ),
        (
            "store_ids",
            shut_secret,
            "'창고'에 여기에서 고를 수 없는 것이 있습니다.",
        ),
        // The document itself shows this name to everybody who may read the document.
        (
            "store_id",
            far_secret,
            "'본 창고'의 '비밀 먼 창고'은(는) 다른 회사의 것입니다.",
        ),
    ];
    for (path, store, text) in cases {
        assert_eq!(link(path, store, false), format!("invalid: {text}"));
    }
    let text = link("store_id", shut_secret, true);
    assert_eq!(
        text,
        "invalid: '본 창고'에 여기에서 고를 수 없는 것이 있습니다."
    );
    let system = shop.run(|tx| tx.set("way.team", team, "store_ids", vec![far_secret]));
    assert!(refused(system).contains("비밀 먼 창고"));
}

/// What was chosen stays chosen when it isn't on offer any more, also where the limit follows something computed.
#[test]
fn an_audit_does_not_check_again_what_was_on_offer() {
    let mut b = builder().unwrap();
    b.model("way.store", "창고")
        .field("name", text("이름").required())
        .field("is_open", boolean("사용"))
        .done()
        .unwrap();
    let store = many2one("창고", "way.store").limit_to(
        field("is_open")
            .eq(true)
            .and(field("name").eq(this("wanted"))),
    );
    b.model("way.team", "팀")
        .field("name", text("이름").required())
        .field("wanted", related("찾는 창고", "name").stored())
        .field("store_id", store)
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let team = shop.run(|tx| {
        let store = tx.create("way.store", vals! { "name" => "가", "is_open" => true })?;
        tx.create("way.team", vals! { "name" => "가", "store_id" => store })
    });
    let team = team.unwrap();
    shop.run(|tx| {
        let store = tx.link("way.team", team, "store_id")?.unwrap();
        tx.set("way.store", store, "is_open", false)
    })
    .unwrap();
    shop.db.audit().unwrap();
    assert!(refused(shop.run(|tx| tx.set("way.team", team, "name", "나"))).contains("고를 수"));
}
