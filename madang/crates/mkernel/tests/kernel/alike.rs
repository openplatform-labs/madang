//! An index keeps four bytes of each value, so different values can look alike to it. Every value is here twice, with an
//! index and without one, and both have to give the same records.

use crate::crash::{Folder, dump};
use crate::random::Dice;
use crate::shop::refused;
use mbase::{Date, DateTime, Dec, Res};
use mkernel::*;

const STATES: [&str; 3] = ["new", "open", "done"];
const KINDS: [&str; 6] = ["number", "amount", "moment", "day", "word", "flag"];
/// The first two look alike in an index, and the next two in a unique key.
const WORDS: [&str; 7] = [
    "상품 8527",
    "상품 71092",
    "상품 91893",
    "상품 124857",
    "",
    "상품",
    "상품 8527 ",
];

fn builder() -> Res<Builder> {
    let mut b = Builder::new();
    b.model("two.item", "물건")
        // Before all others, so that long ones push them far away.
        .field("note", multiline("메모"))
        .field("number", integer("수").indexed())
        .field("amount", decimal("금액").digits(6).indexed())
        .field("moment", datetime("때").indexed())
        .field("day", date("날").indexed())
        .field("word", text("말").indexed())
        .field("flag", boolean("표시").indexed())
        .field("state", choice("상태", &STATES.map(|it| (it, it))))
        .field("above_id", many2one("위", "two.item"))
        .field("other_ids", many2many("다른 것", "two.item"))
        .field("plain_number", integer("수"))
        .field("plain_amount", decimal("금액").digits(6))
        .field("plain_moment", datetime("때"))
        .field("plain_day", date("날"))
        .field("plain_word", text("말"))
        .field("plain_flag", boolean("표시"))
        .field("plain_state", text("상태"))
        .done()?;
    b.model("two.key", "열쇠")
        .field("word", text("말"))
        .field("number", integer("수"))
        .unique(&["word"], "이미 있는 말입니다.")
        .done()?;
    Ok(b)
}

/// Around the places where an index starts to leave out bits, and close to the largest number.
fn whole(dice: &mut Dice) -> i64 {
    let near = i64::from(dice.number(7)).saturating_sub(3);
    let base: i64 = match dice.below(6) {
        0 | 1 => 0,
        2 => 1 << 24,
        3 => 1 << 40,
        4 => 9_000_000_000,
        _ => 99_999_999_999_996,
    };
    let number = base.saturating_add(near);
    if dice.one_in(2) {
        number.checked_neg().unwrap_or(i64::MIN)
    } else {
        number
    }
}

fn value(kind: &str, dice: &mut Dice) -> Res<Value> {
    if dice.one_in(9) {
        return Ok(match kind {
            "number" => Value::Int(0),
            "amount" => Value::Dec(Dec::ZERO),
            "flag" => Value::Bool(false),
            _ => Value::Null,
        });
    }
    let near = i64::from(dice.number(300));
    Ok(match kind {
        "number" => Value::Int(whole(dice)),
        "amount" => {
            let wide = i128::from(whole(dice)).wrapping_mul(i128::from(near.clamp(1, 90)));
            Value::Dec(Dec::from_raw(wide)?)
        }
        "moment" => Value::DateTime(DateTime::from_secs(1_763_600_000_i64.saturating_add(near))?),
        "day" => Value::Date(Date::from_days(dice.number(60).saturating_sub(30))?),
        "flag" => Value::Bool(dice.one_in(2)),
        _ => Value::from(WORDS[dice.below(WORDS.len())]),
    })
}

fn values(dice: &mut Dice, ids: &[i64]) -> Res<Vals> {
    let mut vals = vals! { "above_id" => dice.pick(ids), "other_ids" => dice.some(ids) };
    for kind in KINDS {
        if dice.one_in(2) {
            let value = value(kind, dice)?;
            vals.put(&format!("plain_{kind}"), value.clone());
            vals.put(kind, value);
        }
    }
    if dice.one_in(2) {
        let state = STATES[dice.below(3)];
        vals.put("state", state);
        vals.put("plain_state", state);
    }
    match dice.below(12) {
        // Too long for the two bytes that a row has for a place.
        0 => vals.put("note", "가".repeat(30_000)),
        1..=3 => vals.put("note", "나".repeat(dice.below(90))),
        _ => {}
    }
    Ok(vals)
}

fn all(tx: &mut Tx) -> Res<Vec<i64>> {
    tx.search("two.item", Domain::All)
}

fn work(tx: &mut Tx, dice: &mut Dice) -> Res<()> {
    let ids = all(tx)?;
    let vals = values(dice, &ids[..ids.len().min(12)])?;
    match dice.below(6) {
        0..=2 => tx.create("two.item", vals).map(|_| ()),
        3 | 4 => {
            // Nothing can be above itself here, but any other may.
            let some: Vec<i64> = dice.some(&ids).into_iter().take(9).collect();
            tx.write("two.item", &some, vals)
        }
        _ => tx.delete("two.item", &dice.some(&ids)[..1.min(ids.len() / 9)]),
    }
}

fn condition(name: &str, test: usize, a: &Value, b: &Value) -> Domain {
    let field = field(name);
    match test {
        0 => field.eq(a.clone()),
        1 => field.lt(a.clone()),
        2 => field.le(a.clone()),
        3 => field.gt(a.clone()),
        4 => field.ge(a.clone()),
        5 => field.is_in(vec![a.clone(), b.clone()]),
        6 => field
            .clone()
            .ge(a.clone())
            .and(self::field(name).le(b.clone())),
        _ => field
            .clone()
            .gt(a.clone())
            .and(self::field(name).lt(b.clone())),
    }
}

fn compare_all(tx: &mut Tx, dice: &mut Dice, seed: u64) -> Res<usize> {
    let mut hits = 0_usize;
    for kind in KINDS.iter().chain(&["state"]) {
        for test in 0..8 {
            let (a, b) = match *kind {
                "state" => (Value::from(STATES[dice.below(3)]), Value::from("done")),
                kind => (value(kind, dice)?, value(kind, dice)?),
            };
            if *kind == "state" && (1..5).contains(&test) || *kind == "state" && test > 5 {
                continue;
            }
            // Among other conditions the smallest list is taken, and alone any.
            let quick = tx.search("two.item", condition(kind, test, &a, &b))?;
            let plain = condition(&format!("plain_{kind}"), test, &a, &b);
            let slow = tx.search("two.item", plain)?;
            assert_eq!(quick, slow, "{seed}: {kind} {test} {a:?} {b:?}");
            hits = hits.saturating_add(quick.len());
        }
    }
    for id in all(tx)? {
        let below = tx.search("two.item", field("above_id").eq(id))?;
        let beside = tx.search("two.item", field("other_ids").is_in(vec![id]))?;
        for other in all(tx)? {
            let is_below = tx.link("two.item", other, "above_id")? == Some(id);
            let is_beside = tx.links("two.item", other, "other_ids")?.contains(&id);
            assert_eq!(below.contains(&other), is_below, "{seed}: {id} {other}");
            assert_eq!(beside.contains(&other), is_beside, "{seed}: {id} {other}");
        }
    }
    Ok(hits)
}

#[test]
fn values_that_look_alike_are_told_apart() {
    let mut hits = 0;
    for seed in 1..=6 {
        let folder = Folder::new(&format!("alike-{seed}"));
        let mut dice = Dice::new(seed);
        let mut db = folder.open(builder().unwrap()).unwrap();
        for _ in 0..12 {
            for _ in 0..10 {
                // A tree must not have circles, which is refused.
                let _ = db.run(&Ctx::system(), |tx| work(tx, &mut dice));
            }
            hits += db
                .run(&Ctx::system(), |tx| compare_all(tx, &mut dice, seed))
                .unwrap();
            db.audit().unwrap();
        }
        if seed % 2 == 0 {
            db.checkpoint().unwrap();
        }
        let before = dump(&mut db);
        drop(db);
        // The start makes the indexes in another way.
        let mut db = folder.open(builder().unwrap()).unwrap();
        assert!(dump(&mut db) == before, "{seed}");
        db.run(&Ctx::system(), |tx| compare_all(tx, &mut dice, seed))
            .unwrap();
        db.audit().unwrap();
    }
    assert!(hits > 5_000, "{hits}");
}

#[test]
fn a_unique_key_refuses_only_the_same_values() {
    let mut db = Db::for_tests(builder().unwrap().build().unwrap(), crate::shop::clock()).unwrap();
    let mut add = |word: &str| {
        db.run(&Ctx::system(), |tx| {
            tx.create("two.key", vals! { "word" => word })
        })
    };
    let first = add(WORDS[2]).unwrap();
    add(WORDS[3]).unwrap();
    assert!(refused(add(WORDS[2])).contains("이미 있는 말입니다."));
    assert!(refused(add(WORDS[3])).contains("이미 있는 말입니다."));
    db.run(&Ctx::system(), |tx| {
        tx.set("two.key", first, "word", "다른 말")
    })
    .unwrap();
    db.run(&Ctx::system(), |tx| {
        tx.create("two.key", vals! { "word" => WORDS[2] })
    })
    .unwrap();
    db.audit().unwrap();
}

/// More records than fit into one piece of an index, added and taken out in different orders.
#[test]
fn an_index_grows_and_shrinks() {
    let mut db = Db::for_tests(builder().unwrap().build().unwrap(), crate::shop::clock()).unwrap();
    let mut dice = Dice::new(7);
    let count = |tx: &mut Tx, number: i32| tx.count("two.item", field("number").eq(number));
    let ids = db
        .run(&Ctx::system(), |tx| {
            let rows =
                (0..6_000).map(|place| vals! { "number" => place % 3, "plain_number" => place });
            let ids = tx.create_many("two.item", rows.collect())?;
            assert_eq!(count(tx, 1)?, 2_000);
            Ok(ids)
        })
        .unwrap();
    db.audit().unwrap();
    let mut left = ids;
    while !left.is_empty() {
        let (gone, stay): (Vec<i64>, Vec<i64>) = left.iter().partition(|_| dice.one_in(2));
        db.run(&Ctx::system(), |tx| {
            tx.delete("two.item", &gone)?;
            let some: Vec<i64> = stay.iter().copied().filter(|_| dice.one_in(9)).collect();
            tx.write("two.item", &some, vals! { "number" => 2 })?;
            let counted = [count(tx, 0)?, count(tx, 1)?, count(tx, 2)?];
            assert_eq!(counted.iter().sum::<usize>(), stay.len());
            Ok(())
        })
        .unwrap();
        db.audit().unwrap();
        left = stay;
    }
}
