//! Searches give what a slow and simple evaluation of their condition gives.

use crate::random::Dice;
use crate::shop::{Shop, builder, day, dec, open, order, refused};
use mbase::Res;
use mkernel::*;

/// Orders and partners with many empty fields.
fn filled() -> Res<Shop> {
    fill(Shop::new()?)
}

fn fill(mut shop: Shop) -> Res<Shop> {
    let (kim, lee, tea, cup) = (shop.kim, shop.lee, shop.tea, shop.cup);
    shop.run(|tx| {
        let good = tx.create(
            "shop.tag",
            vals! { "name" => "단골", "partner_ids" => vec![kim] },
        )?;
        tx.create(
            "shop.tag",
            vals! { "name" => "새 손님", "partner_ids" => vec![kim, lee] },
        )?;
        let below = tx.create(
            "shop.partner",
            vals! { "name" => "Kim & Co", "parent_id" => kim },
        )?;
        let deep = tx.create(
            "shop.partner",
            vals! { "name" => "창구 100%", "parent_id" => below, "tag_ids" => vec![good] },
        )?;
        tx.create(
            "shop.partner",
            vals! { "name" => "옛날", "active" => false, "email" => "old@example.com" },
        )?;
        for (place, partner) in [kim, lee, below, deep, kim, lee].into_iter().enumerate() {
            let lines = [(tea, 3), (cup, 1), (tea, 0)];
            let id = tx.create("shop.order", order(partner, &lines[..place % 4]))?;
            let date = if place % 3 == 0 {
                Value::Null
            } else {
                day("2026-03-10")
                    .add_days(i32::try_from(place).unwrap_or(0))?
                    .into()
            };
            let note = if place % 2 == 0 {
                ""
            } else {
                "빨리 100% 부탁"
            };
            tx.write(
                "shop.order",
                &[id],
                vals! { "date" => date, "note" => note },
            )?;
            if place == 3 {
                tx.set("shop.order", id, "state", "open")?;
            }
        }
        Ok(())
    })?;
    Ok(shop)
}

fn some_condition(dice: &mut Dice, depth: usize) -> Domain {
    if let Some(depth) = depth.checked_sub(1)
        && dice.one_in(2)
    {
        let parts = (0..dice.below(4))
            .map(|_| some_condition(dice, depth))
            .collect();
        return match dice.below(4) {
            0 => Domain::And(parts),
            1 => Domain::Or(parts),
            2 => some_condition(dice, depth).negate(),
            _ => field("line_ids").any(line_condition(dice)),
        };
    }
    let number = i64::from(dice.number(7));
    match dice.below(26) {
        0 => field("partner_id").eq(number),
        1 => field("partner_id").ne(number),
        2 => field("partner_id").is_in(vec![number, 1]),
        3 => field("partner_id").not_in(Vec::<i64>::new()),
        4 => field("partner_id.parent_id").is_empty(),
        5 => field("partner_id").child_of(number),
        6 => field("partner_id.parent_id").parent_of(number),
        7 => field("partner_id.name").contains("kim"),
        8 => field("partner_id").contains("ㄱㄱㄴ"),
        9 => field("note").contains("100%"),
        10 => field("note").is_set(),
        11 => field("note").ne("빨리 100% 부탁"),
        12 => field("date").lt(day("2026-03-12")),
        13 => field("date").ge(day("2026-03-12")),
        14 => field("date").is_empty(),
        15 => field("state").is_in(["draft", "done"]),
        16 => field("total").gt(dec(4500)),
        17 => field("line_count").le(number),
        18 => field("line_ids").is_empty(),
        19 => field("line_ids").eq(number),
        20 => field("line_ids.product_id").eq(number),
        21 => field("line_ids.quantity").ne(0),
        22 => field("partner_id.tag_ids").eq(number),
        23 => field("partner_id.tag_ids.name").starts_with("단"),
        24 => field("id").le(number),
        _ => field("is_big").eq(false),
    }
}

fn line_condition(dice: &mut Dice) -> Domain {
    let quantity = field("quantity").gt(dice.number(4));
    quantity.and(field("product_id").eq(i64::from(dice.number(3))))
}

/// The partners that `a_search_leads_past_hidden_records` hides.
const HIDDEN: [i64; 2] = [1, 4];

/// The meaning of a condition, one record at a time and without indexes, plans or negation tricks.
fn holds(tx: &mut Tx, model: &str, id: i64, domain: &Domain) -> Res<bool> {
    means(tx, model, id, domain, &[])
}

/// The same for someone who can't see these partners.
fn means(tx: &mut Tx, model: &str, id: i64, domain: &Domain, hidden: &[i64]) -> Res<bool> {
    Ok(match domain {
        Domain::All => true,
        Domain::Nothing => false,
        Domain::Not(inner) => !means(tx, model, id, inner, hidden)?,
        Domain::Trusted(inner) => means(tx, model, id, inner, hidden)?,
        Domain::And(parts) => {
            let mut result = true;
            for part in parts {
                result &= means(tx, model, id, part, hidden)?;
            }
            result
        }
        Domain::Or(parts) => {
            let mut result = false;
            for part in parts {
                result |= means(tx, model, id, part, hidden)?;
            }
            result
        }
        Domain::Exists { path, inside } => {
            let mut result = false;
            for line in tx.links(model, id, path)? {
                result |= means(tx, "shop.line", line, inside, hidden)?;
            }
            result
        }
        Domain::Allowed { .. } => false,
        Domain::Test { path, op, value } => {
            let values = match value {
                Operand::Value(value) => vec![value.clone()],
                Operand::OneOf(values) => values.clone(),
                other => panic!("{other:?} is not used here"),
            };
            let mut result = false;
            let partner = match model {
                "shop.order" => tx.link(model, id, "partner_id")?,
                _ => None,
            };
            let is_hidden = path.starts_with("partner_id.")
                && partner.is_some_and(|partner| hidden.contains(&partner));
            let found = if !is_hidden {
                found_values(tx, model, id, path)?
            } else if path == "partner_id.tag_ids.name" {
                Vec::new()
            } else {
                vec![Value::Null]
            };
            for found in found {
                result |= passes(tx, &found, *op, &values)?;
            }
            result
        }
    })
}

/// Everything at the end of a path, or one empty value if an x2many there has nothing.
fn found_values(tx: &mut Tx, model: &str, id: i64, path: &str) -> Res<Vec<Value>> {
    let many = ["line_ids", "partner_id.tag_ids"]
        .into_iter()
        .find(|many| path.starts_with(many));
    let Some(many) = many else {
        return Ok(vec![tx.get(model, id, path)?]);
    };
    let ids = tx.links(model, id, many)?;
    let Some(rest) = path
        .strip_prefix(many)
        .and_then(|rest| rest.strip_prefix('.'))
    else {
        if ids.is_empty() {
            return Ok(vec![Value::Null]);
        }
        return Ok(ids.into_iter().map(Value::Ref).collect());
    };
    let target = if many == "line_ids" {
        "shop.line"
    } else {
        "shop.tag"
    };
    let mut found = Vec::new();
    for id in ids {
        found.push(tx.get(target, id, rest)?);
    }
    Ok(found)
}

fn passes(tx: &mut Tx, found: &Value, op: Op, values: &[Value]) -> Res<bool> {
    let mut first = values.first().cloned().unwrap_or_default();
    if let (Value::Dec(_), Value::Int(number)) = (found, &first) {
        first = dec(i32::try_from(*number).unwrap_or(0)).into();
    }
    let is_same = |one: &Value, other: &Value| match (one, other) {
        (Value::Ref(one) | Value::Int(one), Value::Ref(other) | Value::Int(other)) => one == other,
        (Value::Dec(one), Value::Int(other)) => *one == dec(i32::try_from(*other).unwrap_or(0)),
        (one, other) => one == other,
    };
    let text = |value: &Value| match value {
        Value::Text(text) => text.clone(),
        _ => String::new(),
    };
    let less =
        |one: &Value, other: &Value| *one != Value::Null && *other != Value::Null && one < other;
    Ok(match op {
        Op::In => values.iter().any(|value| is_same(found, value)),
        Op::Less => less(found, &first),
        Op::LessOrEqual => less(found, &first) || is_same(found, &first),
        Op::Greater => less(&first, found),
        Op::GreaterOrEqual => less(&first, found) || is_same(found, &first),
        Op::Contains => {
            let found = match found {
                Value::Ref(id) => tx.text("shop.partner", *id, "name")?,
                other => text(other),
            };
            mbase::text::contains(&found, &text(&first))
        }
        Op::StartsWith => text(found).starts_with(&text(&first)),
        Op::Under => {
            let (Value::Ref(below), Value::Int(above)) = (found, &first) else {
                return Ok(false);
            };
            line_up(tx, *below)?.contains(above)
        }
        Op::Above => {
            let (Value::Ref(above), Value::Int(below)) = (found, &first) else {
                return Ok(false);
            };
            tx.exists("shop.partner", *below)? && line_up(tx, *below)?.contains(above)
        }
    })
}

fn line_up(tx: &mut Tx, id: i64) -> Res<Vec<i64>> {
    let mut found = Vec::new();
    let mut here = Some(id);
    while let Some(id) = here {
        found.push(id);
        here = tx.link("shop.partner", id, "parent_id")?;
    }
    Ok(found)
}

#[test]
fn a_search_finds_what_the_condition_means() {
    let mut shop = filled().unwrap();
    let mut dice = Dice::new(5);
    shop.run(|tx| {
        let all = tx.search("shop.order", Domain::All)?;
        assert_eq!(all.len(), 6);
        for _ in 0..3000 {
            let domain = some_condition(&mut dice, 3);
            let mut want = Vec::new();
            for id in &all {
                if holds(tx, "shop.order", *id, &domain)? {
                    want.push(*id);
                }
            }
            assert_eq!(tx.search("shop.order", domain.clone())?, want, "{domain:?}");
            assert_eq!(tx.count("shop.order", domain.clone())?, want.len());
            let rest: Vec<i64> = all
                .iter()
                .copied()
                .filter(|id| !want.contains(id))
                .collect();
            assert_eq!(
                tx.search("shop.order", domain.clone().negate())?,
                rest,
                "not {domain:?}"
            );
        }
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_search_leads_past_hidden_records() {
    let mut b = builder().unwrap();
    b.extend("shop.partner")
        .restrict("r", field("id").not_in(HIDDEN))
        .done()
        .unwrap();
    let mut shop = fill(open(b).unwrap()).unwrap();
    let clerk = Ctx::user(shop.user("clerk", &["shop.clerk"]).unwrap());
    let mut dice = Dice::new(8);
    for _ in 0..1500 {
        let domain = some_condition(&mut dice, 3);
        let want = shop.run(|tx| {
            let mut want = Vec::new();
            for id in tx.search("shop.order", Domain::All)? {
                if means(tx, "shop.order", id, &domain, &HIDDEN)? {
                    want.push(id);
                }
            }
            Ok(want)
        });
        let found = shop.db.run(&clerk, |tx| {
            for id in tx.search("shop.order", Domain::All)? {
                let is_found = want.as_ref().is_ok_and(|want| want.contains(&id));
                assert_eq!(tx.matches("shop.order", id, &domain)?, is_found);
            }
            tx.search("shop.order", domain.clone())
        });
        assert_eq!(found, want, "{domain:?}");
    }
}

#[test]
fn archived_records_are_out_of_sight() {
    let mut shop = filled().unwrap();
    shop.run(|tx| {
        let old = field("name").eq("옛날");
        assert!(tx.search("shop.partner", old.clone())?.is_empty());
        assert_eq!(
            tx.page("shop.partner", &Query::new(old.clone()).archived())?
                .len(),
            1
        );
        assert_eq!(
            tx.search("shop.partner", old.and(field("active").eq(false)))?
                .len(),
            1
        );
        assert!(
            tx.suggest("shop.partner", "옛날", Domain::All, 5)?
                .is_empty()
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_name_made_of_two_fields_is_found_by_what_the_screen_shows() {
    let mut shop = filled().unwrap();
    shop.run(|tx| {
        let both = vals! { "name" => "누리 상회", "email" => "nuri@shop.example" };
        let nuri = tx.create("shop.partner", both)?;
        tx.create("shop.partner", vals! { "name" => "상회 누리마을" })?;
        let mut ids = |text: &str| -> Res<Vec<i64>> {
            let found = tx.suggest("shop.partner", text, Domain::All, 5)?;
            Ok(found.into_iter().map(|(id, _)| id).collect())
        };
        assert_eq!(ids("nuri@shop 누리")?, vec![nuri]);
        assert_eq!(ids("nuri@shop 없는말")?, Vec::<i64>::new());
        // What stands there as it was typed goes before what only has the words.
        assert_eq!(ids("누리 상회")?, vec![nuri]);
        Ok(())
    })
    .unwrap();
}

#[test]
fn order_and_pages() {
    let mut shop = filled().unwrap();
    shop.run(|tx| {
        let ids =
            |tx: &mut Tx, order: &str| tx.page("shop.order", &Query::new(Domain::All).order(order));
        // Empty values come last, and first the other way round.
        let up = ids(tx, "date")?;
        assert_eq!(up, vec![2, 3, 5, 6, 1, 4]);
        let mut down = ids(tx, "date desc, id desc")?;
        down.reverse();
        assert_eq!(down, up);
        // A partner sorts by the order of partners, which is their name.
        assert_eq!(ids(tx, "partner_id, id desc")?, vec![3, 5, 1, 6, 2, 4]);
        // A state by its place among the options, not by its key.
        assert_eq!(ids(tx, "state desc")?[0], 4);
        assert_eq!(
            ids(tx, "line_count desc, total desc, id")?,
            vec![4, 3, 2, 6, 1, 5]
        );
        let page = Query::new(Domain::All).order("date").page(1, 2);
        assert_eq!(tx.page("shop.order", &page)?, up[1..3]);
        assert!(
            tx.page("shop.order", &Query::new(Domain::All).page(99, 5))?
                .is_empty()
        );
        assert_eq!(
            tx.search("shop.order", Domain::All)?,
            vec![4, 1, 6, 5, 3, 2]
        );
        assert!(refused(ids(tx, "line_ids")).starts_with("bug:"));
        assert!(refused(ids(tx, "date sideways")).starts_with("bug:"));
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_search_sees_what_is_not_computed_yet() {
    let mut shop = filled().unwrap();
    let tea = shop.tea;
    shop.run(|tx| {
        let rich = field("total").ge(dec(1_000_000));
        assert!(tx.search("shop.order", rich.clone())?.is_empty());
        let line = tx.find(
            "shop.line",
            field("order_id").eq(2).and(field("product_id").eq(tea)),
        )?;
        tx.set("shop.line", line.unwrap_or(0), "quantity", 1000)?;
        assert_eq!(tx.search("shop.order", rich)?, vec![2]);
        let by_total = Query::new(Domain::All).order("total desc").page(0, 1);
        assert_eq!(tx.page("shop.order", &by_total)?, vec![2]);
        Ok(())
    })
    .unwrap();
}

#[test]
fn pickers_offer_what_the_form_allows() {
    let mut b = crate::shop::builder().unwrap();
    b.extend("shop.order")
        .field(
            "contact_id",
            many2one("받는 사람", "shop.partner")
                .limit_to(field("id").child_of(this("partner_id"))),
        )
        .done()
        .unwrap();
    let mut shop = crate::shop::open(b).unwrap();
    let (kim, lee, tea) = (shop.kim, shop.lee, shop.tea);
    let below = shop
        .run(|tx| {
            tx.create(
                "shop.partner",
                vals! { "name" => "창구", "parent_id" => kim },
            )
        })
        .unwrap();
    let id = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| {
        let form = vals! { "partner_id" => kim };
        let found = tx.pick("shop.order", "contact_id", &form, "", 10)?;
        assert_eq!(
            found,
            [(kim, "김가네".to_string()), (below, "창구".to_string())]
        );
        assert_eq!(
            tx.pick("shop.order", "contact_id", &form, "ㅊㄱ", 10)?
                .len(),
            1
        );
        assert!(
            tx.pick("shop.order", "contact_id", &vals! {}, "", 10)?
                .is_empty()
        );
        tx.set("shop.order", id, "contact_id", below)
    })
    .unwrap();
    // The choice is checked again when what it depends on changes.
    let text = refused(shop.run(|tx| tx.set("shop.order", id, "partner_id", lee)));
    assert!(text.contains("'받는 사람'"), "{text}");
}

#[test]
fn a_form_can_say_what_is_at_the_end_of_a_path() {
    let mut b = crate::shop::builder().unwrap();
    b.extend("shop.order")
        .field(
            "contact_id",
            many2one("받는 사람", "shop.partner")
                .limit_to(field("parent_id").eq(this("partner_id.parent_id"))),
        )
        .done()
        .unwrap();
    let mut shop = crate::shop::open(b).unwrap();
    let (kim, lee) = (shop.kim, shop.lee);
    shop.run(|tx| {
        tx.set("shop.partner", lee, "parent_id", kim)?;
        // The partner of the form isn't saved with this parent yet.
        let form = vals! { "partner_id" => kim, "partner_id.parent_id" => kim };
        let found = tx.pick("shop.order", "contact_id", &form, "", 10)?;
        assert_eq!(found.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [lee]);
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_related_field_has_its_own_limit() {
    let mut b = crate::shop::builder().unwrap();
    b.extend("shop.order")
        .field(
            "above_id",
            related("위", "partner_id.parent_id")
                .editable()
                .limit_to(field("id").ne(this("partner_id"))),
        )
        .done()
        .unwrap();
    let mut shop = crate::shop::open(b).unwrap();
    let (kim, lee, tea) = (shop.kim, shop.lee, shop.tea);
    let id = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| {
        let form = vals! { "partner_id" => kim };
        let found = tx.pick("shop.order", "above_id", &form, "", 10)?;
        assert!(found.iter().any(|(id, _)| *id == lee));
        assert!(!found.iter().any(|(id, _)| *id == kim));
        tx.set("shop.order", id, "above_id", lee)?;
        assert_eq!(tx.link("shop.partner", kim, "parent_id")?, Some(lee));
        Ok(())
    })
    .unwrap();
}

#[test]
fn conditions_on_the_user_and_the_clock() {
    let mut shop = filled().unwrap();
    let clerk = shop.user("clerk", &["shop.clerk"]).unwrap();
    shop.run(|tx| tx.write("shop.order", &[2, 3], vals! { "user_id" => clerk }))
        .unwrap();
    shop.db
        .run(&Ctx::user(clerk), |tx| {
            assert_eq!(tx.search("shop.order", field("user_id").eq(me()))?.len(), 2);
            assert_eq!(
                tx.search("shop.order", field("company_id").eq(my_company()))?
                    .len(),
                6
            );
            assert_eq!(tx.search("shop.order", field("date").le(today()))?.len(), 4);
            assert_eq!(
                tx.search("shop.order", field("create_date").lt(now()))?
                    .len(),
                0
            );
            assert_eq!(
                tx.search("shop.order", field("create_date").le(now()))?
                    .len(),
                6
            );
            assert!(tx.matches("shop.order", 2, &field("user_id").eq(me()))?);
            Ok(())
        })
        .unwrap();
}
