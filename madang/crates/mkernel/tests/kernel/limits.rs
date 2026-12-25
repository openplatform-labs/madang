//! Sizes, depths and values at the very end of what there is. Whatever a user can enter gives a result or an error.

use crate::shop::{Shop, builder, day, dec, open, refused};
use mbase::{DateTime, Dec, Res, Zone};
use mkernel::*;

#[test]
fn a_moved_branch_counts_its_height() {
    let mut b = builder().unwrap();
    b.model("shop.box", "상자")
        .field("name", text("이름"))
        .field("parent_id", many2one("상위", "shop.box"))
        .parent("parent_id")
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let chain = |tx: &mut Tx, len: usize| -> Res<Vec<i64>> {
        let mut ids: Vec<i64> = Vec::new();
        for _ in 0..len {
            let above = ids.last().copied();
            ids.push(tx.create("shop.box", vals! { "parent_id" => above })?);
        }
        Ok(ids)
    };
    shop.run(|tx| {
        let one = chain(tx, 20)?;
        let two = chain(tx, 20)?;
        let moved = tx.attempt(|tx| tx.set("shop.box", two[0], "parent_id", one[19]));
        assert!(refused(moved).contains("너무 깊습니다"));
        // Exactly 32 levels are fine, and one more isn't, whichever way it is made.
        tx.set("shop.box", two[0], "parent_id", one[11])?;
        let below = vals! { "parent_id" => two[19] };
        assert!(refused(tx.attempt(|tx| tx.create("shop.box", below))).contains("너무 깊습니다"));
        let above = tx.search("shop.box", field("id").parent_of(two[19]))?;
        assert_eq!(above.len(), 32);
        Ok(())
    })
    .unwrap();
}

fn code_of(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let above = tx.text("shop.box", *id, "parent_id.path")?;
        tx.assign("shop.box", *id, "prefix", format!("{above}/"))?;
    }
    Ok(())
}

fn path_of(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let prefix = tx.text("shop.box", *id, "prefix")?;
        let name = tx.text("shop.box", *id, "name")?;
        tx.assign("shop.box", *id, "path", format!("{prefix}{name}"))?;
    }
    Ok(())
}

#[test]
fn the_deepest_tree_is_computed() {
    let mut b = builder().unwrap();
    b.model("shop.box", "상자")
        .field("name", text("이름").default("b"))
        .field("parent_id", many2one("상위", "shop.box"))
        .field(
            "prefix",
            text("앞")
                .compute(code_of, &["parent_id.path"])
                .recursive()
                .stored(),
        )
        .field(
            "path",
            text("경로")
                .compute(path_of, &["prefix", "name"])
                .recursive()
                .stored(),
        )
        .parent("parent_id")
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let path = shop.run(|tx| {
        let mut ids: Vec<i64> = Vec::new();
        for _ in 0..32 {
            ids.push(tx.create("shop.box", vals! {})?);
        }
        for pair in ids.windows(2) {
            // The last ones are the top.
            tx.set("shop.box", pair[0], "parent_id", pair[1])?;
        }
        tx.text("shop.box", ids[0], "path")
    });
    assert_eq!(path.unwrap(), "/b".repeat(32));
}

#[test]
fn a_condition_can_be_as_long_as_it_likes() {
    let mut shop = Shop::new().unwrap();
    let kim = shop.kim;
    let mut any = Domain::Nothing;
    let mut all = Domain::All;
    for id in 0..50_000 {
        any = any.or(field("id").eq(id));
        all = all.and(field("id").ne(100_000 + id));
    }
    let found =
        shop.run(|tx| tx.search("shop.partner", any.and(all).and(field("name").eq("김가네"))));
    assert_eq!(found, Ok(vec![kim]));
}

#[test]
fn the_last_day_does_not_break_a_report() {
    let mut shop = Shop::new().unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| tx.set("shop.order", id, "date", day("9999-12-31")))
        .unwrap();
    for by in [
        "date",
        "date:day",
        "date:week",
        "date:month",
        "date:quarter",
        "date:year",
    ] {
        shop.run(|tx| {
            let groups = tx.group("shop.order", Domain::All, &[by], &["total"])?;
            assert_eq!(
                tx.search("shop.order", groups[0].domain.clone())?,
                vec![id],
                "{by}"
            );
            Ok(())
        })
        .unwrap();
    }
}

#[test]
fn moments_at_the_end_of_time() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .field("at_time", datetime("때"))
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    for text in ["9999-12-30T23:59:59", "0001-01-02T00:00:00"] {
        let moment = DateTime::parse(text, Zone::UTC).unwrap();
        shop.run(|tx| tx.set("shop.order", id, "at_time", moment))
            .unwrap();
        for period in ["day", "week", "month", "quarter", "year"] {
            let key = format!("at_time:{period}");
            let groups = shop.run(|tx| tx.group("shop.order", Domain::All, &[key.as_str()], &[]));
            let groups = groups.unwrap_or_else(|error| panic!("{text} {period} {error:?}"));
            let found = shop
                .run(|tx| tx.search("shop.order", groups[0].domain.clone()))
                .unwrap();
            assert_eq!(found, vec![id], "{text} {period} {:?}", groups[0]);
        }
    }
}

#[test]
fn cascade_cycles_and_long_chains() {
    let mut b = builder().unwrap();
    b.model("shop.ring", "고리")
        .field("next_id", many2one("다음", "shop.ring").on_delete_cascade())
        .field("before_ids", one2many("앞", "shop.ring", "next_id"))
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    shop.run(|tx| {
        let mut ids = vec![tx.create("shop.ring", vals! {})?];
        for _ in 0..20_000 {
            let last = *ids.last().unwrap();
            ids.push(tx.create("shop.ring", vals! { "next_id" => last })?);
        }
        tx.set("shop.ring", ids[0], "next_id", *ids.last().unwrap())?;
        let alone = tx.create("shop.ring", vals! {})?;
        tx.set("shop.ring", alone, "next_id", alone)?;
        tx.delete("shop.ring", &[ids[77]])?;
        assert_eq!(tx.search("shop.ring", Domain::All)?, vec![alone]);
        tx.delete("shop.ring", &[alone])
    })
    .unwrap();
    shop.db.audit().unwrap();
}

#[test]
fn numbers_and_ids_that_do_not_fit() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    let huge = Dec::parse("999999999999999").unwrap();
    let id = shop.order(&[(tea, 1)]).unwrap();
    let before = shop.dump().unwrap();
    let bad = shop.run(|tx| {
        let line = tx.links("shop.order", id, "line_ids")?[0];
        tx.set("shop.line", line, "quantity", huge)
    });
    assert_eq!(refused(bad), "overflow");
    for value in [i64::MAX, i64::MIN, i64::MIN + 1] {
        assert!(
            shop.run(|tx| tx.create(
                "shop.line",
                vals! { "sequence" => value, "product_id" => tea, "order_id" => id }
            ))
            .is_err()
        );
        assert!(
            shop.run(|tx| tx.write(
                "shop.order",
                &[id],
                vals! { "line_ids" => vec![Cmd::Delete(value)] }
            ))
            .is_err()
        );
        assert!(
            shop.run(|tx| tx.write(
                "shop.order",
                &[id],
                vals! { "line_ids" => vec![Cmd::Update(value, vals! {})] }
            ))
            .is_err()
        );
        assert!(
            shop.run(|tx| tx.write(
                "shop.order",
                &[id],
                vals! { "line_ids" => vec![Cmd::Link(value)] }
            ))
            .is_err()
        );
        assert!(
            shop.run(|tx| tx.write("shop.order", &[id], vals! { "line_ids" => vec![value] }))
                .is_err()
        );
        assert!(
            shop.run(|tx| tx.set("shop.partner", kim, "tag_ids", vec![value]))
                .is_err()
        );
        assert!(
            shop.run(|tx| tx.set("shop.partner", kim, "parent_id", value))
                .is_err()
        );
        assert!(shop.run(|tx| tx.get("shop.order", value, "total")).is_err());
        assert!(shop.run(|tx| tx.delete("shop.order", &[value])).is_err());
        assert!(
            shop.run(|tx| tx.save("shop.order", Some(id), value, vals! {}))
                .is_err()
        );
        assert!(
            shop.run(|tx| tx.draft("shop.order", Some(value), vals! {}, vals! {}, &[]))
                .is_err()
        );
        assert_eq!(
            shop.run(|tx| tx.count("shop.order", field("id").eq(value)))
                .unwrap(),
            0
        );
        assert_eq!(
            shop.run(|tx| tx.count("shop.partner", field("id").child_of(value)))
                .unwrap(),
            0
        );
    }
    shop.run(|tx| {
        tx.page(
            "shop.order",
            &Query::new(Domain::All).page(usize::MAX, usize::MAX),
        )
    })
    .unwrap();
    shop.run(|tx| {
        tx.suggest(
            "shop.partner",
            &"가".repeat(100_000),
            Domain::All,
            usize::MAX,
        )
    })
    .unwrap();
    assert_eq!(shop.dump().unwrap(), before);
}

#[test]
fn strange_paths_orders_and_periods() {
    let mut shop = Shop::new().unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    let long = vec!["partner_id"; 100_000].join(".");
    let deep = format!("partner_id{}", ".parent_id".repeat(100_000));
    for path in [
        "",
        ".",
        "..",
        "partner_id.",
        ".partner_id",
        "partner_id..name",
        "nope",
        "total.name",
        "partner_id nope",
        long.as_str(),
        deep.as_str(),
        "\0",
        "가",
    ] {
        assert!(
            shop.run(|tx| tx.get("shop.order", id, path)).is_err(),
            "{path:.20}"
        );
        assert!(
            shop.run(|tx| tx.search("shop.order", field(path).eq(1)))
                .is_err(),
            "{path:.20}"
        );
        assert!(
            shop.run(|tx| tx.group("shop.order", Domain::All, &[path], &[]))
                .is_err(),
            "{path:.20}"
        );
        assert!(
            shop.run(|tx| tx.group("shop.order", Domain::All, &["state"], &[path]))
                .is_err(),
            "{path:.20}"
        );
        assert!(
            shop.run(|tx| tx.draft("shop.order", Some(id), vals! {}, vals! {}, &[path]))
                .is_err(),
            "{path:.20}"
        );
        assert!(
            shop.run(|tx| tx.write("shop.order", &[id], vals! { path => 1 }))
                .is_err(),
            "{path:.20}"
        );
        assert!(
            shop.run(|tx| tx.get(path, id, "name")).is_err(),
            "{path:.20}"
        );
        assert!(
            shop.run(|tx| tx.run_action("shop.order", path, &[id], &vals! {}))
                .is_err(),
            "{path:.20}"
        );
        if !path.is_empty() {
            let query = Query::new(Domain::All).order(path);
            assert!(
                shop.run(|tx| tx.page("shop.order", &query)).is_err(),
                "{path:.20}"
            );
        }
    }
    for order in [
        "name desc desc",
        "name up",
        ",",
        "name,,date",
        " ",
        "line_ids",
        "desc",
    ] {
        let query = Query::new(Domain::All).order(order);
        let result = shop.run(|tx| tx.page("shop.order", &query));
        assert!(result.is_err(), "{order}");
    }
    for key in [
        "date:century",
        "date:",
        ":",
        "state:year",
        "date:year:year",
        "line_ids",
        "partner_id.tag_ids",
    ] {
        let result = shop.run(|tx| tx.group("shop.order", Domain::All, &[key], &["total"]));
        assert!(result.is_err(), "{key}");
    }
    // The same thing many times is only useless.
    let groups = shop.run(|tx| tx.group("shop.order", Domain::All, &["state"; 40], &["total"; 3]));
    assert_eq!(groups.unwrap()[0].sums, vec![dec(1500); 3]);
}

/// If each link were written by itself, this would take minutes.
#[test]
fn thousands_of_links_are_written_at_once() {
    let mut shop = Shop::new().unwrap();
    let kim = shop.kim;
    let clerk = Ctx::user(shop.user("clerk", &["shop.clerk"]).unwrap());
    let named = |_| vals! { "name" => "하나" };
    let (tag, tags, partners) = shop
        .run(|tx| {
            let tags = tx.create_many("shop.tag", (0..5000).map(named).collect())?;
            let partners = tx.create_many("shop.partner", (0..5000).map(named).collect())?;
            Ok((tags[0], tags, partners))
        })
        .unwrap();
    for ctx in [Ctx::system(), clerk] {
        for (model, id, name, ids) in [
            ("shop.tag", tag, "partner_ids", &partners),
            ("shop.partner", kim, "tag_ids", &tags),
        ] {
            for (commands, count) in [
                (Input::from(ids.clone()), 5000),
                (Input::from(vec![Cmd::Clear]), 0),
                (Input::from(vec![Cmd::Set(ids.clone())]), 5000),
                (Input::from(Vec::<i64>::new()), 0),
            ] {
                let found = shop.db.run(&ctx, |tx| {
                    tx.set(model, id, name, commands)?;
                    tx.links(model, id, name)
                });
                assert_eq!(found.unwrap().len(), count);
            }
        }
    }
    shop.db.audit().unwrap();
}

/// Partners within partners within partners.
fn matryoshka(depth: usize) -> Vals {
    let mut vals = vals! { "name" => "속" };
    for _ in 1..depth {
        vals = vals! { "name" => "겉", "child_ids" => vec![Cmd::Create(vals)] };
    }
    vals
}

#[test]
fn lines_within_lines_fit_the_stack() {
    let mut shop = Shop::new().unwrap();
    // This runs without optimization and on half of the stack that a request gets.
    for depth in [9, 10, 30, 31, 33, 200] {
        let result = shop.run(|tx| {
            let top = tx.create("shop.partner", matryoshka(depth))?;
            tx.search("shop.partner", field("id").child_of(top))
        });
        match result {
            Ok(ids) => assert_eq!(ids.len(), depth),
            Err(error) => assert!(depth > 30, "{depth}: {error}"),
        }
        let saved = shop.run(|tx| tx.save("shop.partner", None, 0, matryoshka(depth)));
        assert_eq!(saved.is_ok(), depth <= 9, "{depth}");
        let drafted =
            shop.run(|tx| tx.draft("shop.partner", None, vals! {}, matryoshka(depth), &[]));
        assert_eq!(drafted.is_ok(), depth <= 9, "{depth}");
    }
    shop.db.audit().unwrap();
}
