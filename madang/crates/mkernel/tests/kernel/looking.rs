//! Searches, counts, pages and groups look through whole tables in quick ways. Here each of them is compared with the
//! slow way: one record after the other, with what a user may read worked out by hand.

use crate::random::Dice;
use crate::shop::clock;
use mbase::{Date, DateTime, Dec, Res};
use mkernel::*;
use std::cmp::Ordering;
use std::collections::BTreeMap;

const STATES: [&str; 4] = ["new", "open", "done", "gone"];
const WORDS: [&str; 6] = ["가나 상사", "나루", "Blue Box", "blau", "ㄱㄴ", "다"];

fn builder() -> Res<Builder> {
    let mut b = Builder::new();
    b.group("way.clerk", "점원", &["base.user"]);
    b.model("way.city", "도시")
        .field("name", text("이름").required())
        .field("is_secret", boolean("비공개"))
        .permit("way.clerk", "crud", field("is_secret").eq(false))
        .done()?;
    b.model("way.partner", "거래처")
        .field("name", text("이름").required())
        .field("points", integer("점수"))
        .field("city_id", many2one("도시", "way.city"))
        .field("parent_id", many2one("위", "way.partner"))
        .field("is_secret", boolean("비공개"))
        .field("active", boolean("사용").default(true))
        .field("doc_ids", one2many("문서", "way.doc", "partner_id"))
        .field("line_ids", one2many("줄", "way.line", "partner_id"))
        .field(
            "doc_count",
            integer("문서 수")
                .compute(count_docs, &["doc_ids"])
                .stored(),
        )
        .parent("parent_id")
        .order("doc_count desc, name")
        .permit("way.clerk", "crud", field("is_secret").eq(false))
        .done()?;
    b.model("way.tag", "꼬리표")
        .field("name", text("이름").required())
        .field("is_secret", boolean("비공개"))
        .permit("way.clerk", "crud", field("is_secret").eq(false))
        .done()?;
    let states: Vec<(&str, &str)> = STATES.iter().map(|it| (*it, *it)).collect();
    b.model("way.doc", "문서")
        .field("name", text("번호"))
        .field("partner_id", many2one("거래처", "way.partner"))
        .field("state", choice("상태", &states).default("new"))
        .field("date", date("날짜").indexed())
        .field("moment", datetime("때"))
        .field("total", decimal("합계").indexed())
        .field("points", related("점수", "partner_id.points"))
        .field(
            "size",
            integer("크기")
                .compute(measure, &["line_ids.quantity"])
                .stored()
                .indexed(),
        )
        .field(
            "weight",
            decimal("무게").compute(weigh, &["line_ids.quantity"]),
        )
        .field("tag_ids", many2many("꼬리표", "way.tag"))
        .field("line_ids", one2many("줄", "way.line", "doc_id"))
        .field("active", boolean("사용").default(true))
        .order("date desc, name")
        .permit(
            "way.clerk",
            "crud",
            field("partner_id.city_id.name").ne("가나 상사"),
        )
        .done()?;
    b.model("way.line", "줄")
        .field(
            "doc_id",
            many2one("문서", "way.doc").required().on_delete_cascade(),
        )
        .field("quantity", integer("수량"))
        .field(
            "partner_id",
            many2one("거래처", "way.partner")
                .compute(take_partner, &["doc_id.partner_id"])
                .stored(),
        )
        .permit("way.clerk", "crud", field("quantity").ne(7))
        .done()?;
    Ok(b)
}

fn count_docs(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let count = tx.links("way.partner", *id, "doc_ids")?.len();
        tx.assign("way.partner", *id, "doc_count", count)?;
    }
    Ok(())
}

fn take_partner(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let partner = tx.link("way.line", *id, "doc_id.partner_id")?;
        tx.assign("way.line", *id, "partner_id", partner)?;
    }
    Ok(())
}

fn quantity(tx: &mut Tx, id: i64) -> Res<i64> {
    let mut whole = 0_i64;
    for line in tx.links("way.doc", id, "line_ids")? {
        whole = whole.saturating_add(tx.int("way.line", line, "quantity")?);
    }
    Ok(whole)
}

fn measure(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let whole = quantity(tx, *id)?;
        tx.assign("way.doc", *id, "size", whole)?;
    }
    Ok(())
}

fn weigh(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let whole = Dec::from_int(quantity(tx, *id)?)?;
        tx.assign("way.doc", *id, "weight", whole)?;
    }
    Ok(())
}

fn word(dice: &mut Dice) -> &'static str {
    WORDS[dice.below(WORDS.len())]
}

fn day(dice: &mut Dice) -> Value {
    let first = Date::parse("2025-11-20").unwrap();
    match dice.one_in(9) {
        true => Value::Null,
        false => Value::Date(first.add_days(dice.number(90)).unwrap()),
    }
}

fn moment(dice: &mut Dice) -> Value {
    let seconds = i64::from(dice.number(9_000_000)).saturating_add(1_763_600_000);
    match dice.one_in(9) {
        true => Value::Null,
        false => Value::DateTime(DateTime::from_secs(seconds).unwrap()),
    }
}

fn all(tx: &mut Tx, model: &str) -> Res<Vec<i64>> {
    tx.sudo(|tx| tx.page(model, &Query::new(Domain::All).order("id").archived()))
}

fn new_doc(tx: &mut Tx, dice: &mut Dice) -> Res<Vals> {
    let (partners, tags) = (all(tx, "way.partner")?, all(tx, "way.tag")?);
    let mut lines = Vec::new();
    for _ in 0..dice.below(4) {
        lines.push(Cmd::Create(vals! { "quantity" => dice.number(9) }));
    }
    Ok(vals! {
        "name" => if dice.one_in(5) { "" } else { word(dice) },
        "partner_id" => dice.pick(&partners).filter(|_| !dice.one_in(8)),
        "state" => STATES[dice.below(4)],
        "date" => day(dice),
        "moment" => moment(dice),
        "total" => Dec::from(dice.number(40).saturating_sub(20)),
        "tag_ids" => dice.some(&tags),
        "line_ids" => lines,
        "active" => !dice.one_in(6),
    })
}

fn fill(tx: &mut Tx, dice: &mut Dice) -> Res<()> {
    let mut cities = Vec::new();
    for _ in 0..5 {
        let vals = vals! { "name" => word(dice), "is_secret" => dice.one_in(3) };
        cities.push(tx.create("way.city", vals)?);
        let vals = vals! { "name" => word(dice), "is_secret" => dice.one_in(3) };
        tx.create("way.tag", vals)?;
    }
    for _ in 0..12 {
        let above = all(tx, "way.partner")?;
        let vals = vals! {
            "name" => word(dice),
            "points" => dice.number(5),
            "city_id" => dice.pick(&cities).filter(|_| !dice.one_in(4)),
            "parent_id" => dice.pick(&above).filter(|_| dice.one_in(3)),
            "is_secret" => dice.one_in(4),
            "active" => !dice.one_in(5),
        };
        tx.create("way.partner", vals)?;
    }
    for _ in 0..dice.below(160).max(40) {
        let vals = new_doc(tx, dice)?;
        tx.create("way.doc", vals)?;
    }
    Ok(())
}

/// Something that leaves computed values due.
fn change(tx: &mut Tx, dice: &mut Dice) -> Res<()> {
    let (docs, partners, lines) = (
        all(tx, "way.doc")?,
        all(tx, "way.partner")?,
        all(tx, "way.line")?,
    );
    let (doc, partner, line) = (dice.pick(&docs), dice.pick(&partners), dice.pick(&lines));
    let (Some(doc), Some(partner), Some(line)) = (doc, partner, line) else {
        return Ok(());
    };
    match dice.below(6) {
        0 => tx.set("way.line", line, "quantity", dice.number(9)),
        1 => tx.set("way.doc", doc, "partner_id", partner),
        2 => tx.set("way.partner", partner, "points", dice.number(5)),
        3 => tx.set("way.doc", doc, "state", STATES[dice.below(4)]),
        4 => tx.delete("way.doc", &[doc]),
        _ => {
            let vals = new_doc(tx, dice)?;
            tx.create("way.doc", vals).map(|_| ())
        }
    }
}

fn test(tx: &mut Tx, dice: &mut Dice) -> Res<Domain> {
    let (partners, tags) = (all(tx, "way.partner")?, all(tx, "way.tag")?);
    let partner = dice.pick(&partners).unwrap_or(0);
    let number = dice.number(5);
    let state = STATES[dice.below(4)];
    Ok(match dice.below(28) {
        0 => field("name").eq(word(dice)),
        1 => field("name").contains(word(dice)),
        2 => field("name").starts_with("Bl"),
        3 => field("partner_id.name").contains(word(dice)),
        4 => field("partner_id").contains(word(dice)),
        5 => field("partner_id.city_id.name").contains(word(dice)),
        6 => field("partner_id").eq(partner),
        7 => field("partner_id").is_empty(),
        8 => field("partner_id").child_of(partner),
        9 => field("partner_id.city_id.is_secret").eq(false),
        10 => field("state").eq(state),
        11 => field("state").is_in([state, "open"]),
        12 => field("state").ne(state),
        13 => field("date").lt(day(dice)),
        14 => field("date").ge(day(dice)),
        15 => field("moment").gt(moment(dice)),
        16 => field("total").le(number),
        17 => field("points").gt(number),
        18 => field("size")
            .ge(number)
            .and(field("size").lt(dice.number(9))),
        19 => field("weight").ge(number),
        20 => field("tag_ids").contains(word(dice)),
        21 => field("tag_ids").is_in(dice.some(&tags)),
        22 => field("line_ids").any(field("quantity").ge(number)),
        23 => field("line_ids.quantity").eq(number),
        24 => field("active").eq(dice.one_in(2)),
        25 => field("partner_id.line_ids").any(field("quantity").eq(number)),
        26 => field("partner_id.line_ids").is_empty(),
        _ => field("partner_id.doc_count").gt(number),
    })
}

fn condition(tx: &mut Tx, dice: &mut Dice, depth: usize) -> Res<Domain> {
    if depth == 0 || dice.one_in(3) {
        return test(tx, dice);
    }
    let depth = depth.saturating_sub(1);
    let one = condition(tx, dice, depth)?;
    Ok(match dice.below(5) {
        0 => one.negate(),
        1 | 2 => one.and(condition(tx, dice, depth)?),
        _ => one.or(condition(tx, dice, depth)?),
    })
}

/// The value at the end of a path, or nothing behind a record that the user may not read.
fn seen(tx: &mut Tx, id: i64, path: &str) -> Res<Option<Value>> {
    let mut model = "way.doc".to_string();
    let mut here = id;
    let mut steps: Vec<&str> = path.split('.').collect();
    let last = steps.pop().unwrap();
    for step in steps {
        let Some(next) = tx.sudo(|tx| tx.link(&model, here, step))? else {
            return Ok(None);
        };
        let target = match &tx.registry().field(&model, step)?.kind {
            Kind::One { to } => to.clone(),
            other => panic!("{step} is {other:?}"),
        };
        if !tx.may_record(&target, next, Access::Read)? {
            return Ok(None);
        }
        (model, here) = (target, next);
    }
    tx.sudo(|tx| tx.get(&model, here, last)).map(Some)
}

fn slowly(tx: &mut Tx, domain: &Domain, archived: bool) -> Res<Vec<i64>> {
    let mut found = Vec::new();
    for id in all(tx, "way.doc")? {
        let is_shown = archived || tx.sudo(|tx| tx.flag("way.doc", id, "active"))?;
        if is_shown
            && tx.may_record("way.doc", id, Access::Read)?
            && tx.matches("way.doc", id, domain)?
        {
            found.push(id);
        }
    }
    Ok(found)
}

const ORDERS: [&str; 11] = [
    "",
    "name",
    "name desc, id desc",
    "partner_id.name, total desc",
    "partner_id.city_id.name desc, name",
    "state, date",
    "date desc",
    "moment",
    "total desc, state desc",
    "weight, size desc",
    "partner_id.doc_count desc, weight",
];

fn compare(a: &Value, b: &Value) -> Ordering {
    match (a, b) {
        (Value::Null, Value::Null) => Ordering::Equal,
        (Value::Null, _) => Ordering::Greater,
        (_, Value::Null) => Ordering::Less,
        (a, b) => a.cmp(b),
    }
}

fn sorted_slowly(tx: &mut Tx, ids: &[i64], order: &str) -> Res<Vec<i64>> {
    let order = if order.is_empty() {
        "date desc, name"
    } else {
        order
    };
    let mut rows = Vec::new();
    for id in ids {
        let mut keys = Vec::new();
        for part in order.split(", ") {
            let path = part.split(' ').next().unwrap();
            let mut value = seen(tx, *id, path)?.unwrap_or_default();
            if let (true, Value::Text(state)) = (path == "state", &value) {
                let place = STATES.iter().position(|it| it == state);
                value = Value::from(place.unwrap());
            }
            keys.push((value, part.ends_with("desc")));
        }
        rows.push((keys, *id));
    }
    rows.sort_by(|(a, _), (b, _)| {
        let mut parts = a
            .iter()
            .zip(b)
            .map(|((a, descending), (b, _))| match descending {
                true => compare(a, b).reverse(),
                false => compare(a, b),
            });
        parts
            .find(|it| *it != Ordering::Equal)
            .unwrap_or(Ordering::Equal)
    });
    Ok(rows.into_iter().map(|(_, id)| id).collect())
}

const WAYS: [&[&str]; 9] = [
    &["state"],
    &["partner_id"],
    &["partner_id.city_id", "state"],
    &["date:month"],
    &["moment:week", "partner_id"],
    &["active", "date:quarter"],
    &["name"],
    &["weight"],
    &["size", "partner_id.doc_count"],
];

/// The ids of each group, by hand.
fn grouped_slowly(tx: &mut Tx, ids: &[i64], ways: &[&str]) -> Res<BTreeMap<Vec<Value>, Vec<i64>>> {
    let mut groups: BTreeMap<Vec<Value>, Vec<i64>> = BTreeMap::new();
    for id in ids {
        let mut keys = Vec::new();
        for way in ways {
            let (path, period) = way.split_once(':').unwrap_or((way, ""));
            // Behind a link that leads nowhere, a number is 0 and a text is empty.
            let without = match path.ends_with("count") {
                true => Value::Int(0),
                false => Value::Null,
            };
            let value = seen(tx, *id, path)?.unwrap_or(without);
            keys.push(match value {
                Value::Date(date) => Value::Date(start(date, period)),
                Value::DateTime(at) => {
                    let start = start(at.date_in(tx.zone()), period);
                    Value::DateTime(DateTime::start_of(start, tx.zone())?)
                }
                value => value,
            });
        }
        groups.entry(keys).or_default().push(*id);
    }
    Ok(groups)
}

fn start(date: Date, period: &str) -> Date {
    let (_, month, _) = date.ymd();
    let month = i32::try_from(month).unwrap();
    match period {
        "week" => date
            .add_days(1_i32.saturating_sub(i32::try_from(date.weekday()).unwrap()))
            .unwrap(),
        "month" => date.month_start(),
        _ => date
            .month_start()
            .add_months(month.wrapping_sub(1).wrapping_rem(3).wrapping_neg())
            .unwrap(),
    }
}

/// A condition on `active` finds the archived records too.
fn is_on_active(domain: &Domain) -> bool {
    format!("{domain:?}").contains("path: \"active\"")
}

fn compare_all(tx: &mut Tx, dice: &mut Dice, domain: &Domain, sees_all: bool) -> Res<()> {
    let order = ORDERS[dice.below(ORDERS.len())];
    let mut query = Query::new(domain.clone()).order(order);
    query.archived = dice.one_in(3);
    let ways = WAYS[dice.below(WAYS.len())];
    // The slow way comes last, since it computes what is due.
    let turns = [[0, 1, 2], [1, 2, 0], [2, 0, 1]][dice.below(3)];
    let mut found = None;
    let mut count = None;
    let mut groups = None;
    for turn in turns {
        match turn {
            0 => found = Some(tx.page("way.doc", &query)?),
            1 => count = Some(tx.count("way.doc", domain.clone())?),
            _ => groups = Some(tx.group("way.doc", domain.clone(), ways, &["total", "points"])?),
        }
    }

    let expected = slowly(tx, domain, query.archived || is_on_active(domain))?;
    let expected = sorted_slowly(tx, &expected, order)?;
    assert_eq!(found.as_ref(), Some(&expected), "{query:?}");
    let (offset, limit) = (dice.below(expected.len().saturating_add(3)), dice.below(12));
    let page = tx.page("way.doc", &query.clone().page(offset, limit))?;
    let part: Vec<i64> = expected.iter().copied().skip(offset).take(limit).collect();
    assert_eq!(page, part, "{offset} {limit} {query:?}");

    let expected = slowly(tx, domain, is_on_active(domain))?;
    assert_eq!(count, Some(expected.len()), "{domain:?}");
    let groups = groups.unwrap_or_default();
    if ways == ["partner_id"] && sees_all {
        let mut partners: Vec<i64> = groups
            .iter()
            .flat_map(|it| it.keys[0].as_ref_id())
            .collect();
        let found = partners.clone();
        partners.sort();
        let mut ranks = Vec::new();
        for partner in partners {
            let count = tx.int("way.partner", partner, "doc_count")?;
            ranks.push((
                count.saturating_neg(),
                tx.text("way.partner", partner, "name")?,
                partner,
            ));
        }
        ranks.sort();
        let ranks: Vec<i64> = ranks.into_iter().map(|(_, _, partner)| partner).collect();
        assert_eq!(found, ranks);
    }
    let by_hand = grouped_slowly(tx, &expected, ways)?;
    assert_eq!(groups.len(), by_hand.len(), "{ways:?} {domain:?}");
    for group in groups {
        let ids = by_hand.get(&group.keys);
        let ids = ids.unwrap_or_else(|| panic!("{:?} of {ways:?} {domain:?}", group.keys));
        assert_eq!(group.count, ids.len());
        let mut sums = vec![Dec::ZERO; 2];
        for id in ids {
            sums[0] = sums[0].add(tx.sudo(|tx| tx.dec("way.doc", *id, "total"))?)?;
            let points = seen(tx, *id, "points")?;
            if let Some(Value::Int(points)) = points {
                sums[1] = sums[1].add(Dec::from_int(points)?)?;
            }
        }
        assert_eq!(group.sums, sums, "{ways:?} {domain:?}");
        let mut again = tx.search("way.doc", group.domain)?;
        again.sort();
        assert_eq!(&again, ids, "{:?} of {ways:?} {domain:?}", group.keys);
    }
    Ok(())
}

fn play(seed: u64, rounds: usize) {
    let mut dice = Dice::new(seed);
    let mut db = Db::in_memory(builder().unwrap().build().unwrap(), clock()).unwrap();
    let clerk = db
        .run(&Ctx::system(), |tx| {
            fill(tx, &mut dice)?;
            let group = tx.xid("group/way.clerk")?;
            let vals = vals! { "name" => "점원", "login" => "clerk", "group_ids" => vec![group] };
            tx.create("res.users", vals)
        })
        .unwrap();
    for _ in 0..rounds {
        let sees_all = dice.one_in(3);
        let ctx = if sees_all {
            Ctx::system()
        } else {
            Ctx::user(clerk)
        };
        db.run(&ctx, |tx| {
            for _ in 0..2 {
                let domain = condition(tx, &mut dice, 3)?;
                compare_all(tx, &mut dice, &domain, sees_all)?;
                tx.sudo(|tx| change(tx, &mut dice))?;
                compare_all(tx, &mut dice, &domain, sees_all)?;
            }
            Ok(())
        })
        .unwrap();
    }
    db.audit().unwrap();
}

#[test]
fn the_quick_ways_find_what_the_slow_way_finds() {
    for seed in 100..=110 {
        play(seed, 25);
    }
}

/// The last search is kept for the next one, but not over a change or for somebody else.
#[test]
fn the_same_search_looks_again_after_a_change() {
    let mut db = Db::in_memory(builder().unwrap().build().unwrap(), clock()).unwrap();
    db.run(&Ctx::system(), |tx| {
        let secret = tx.create("way.tag", vals! { "name" => "가", "is_secret" => true })?;
        tx.create("way.tag", vals! { "name" => "가" })?;
        let wanted = field("name").eq("가");
        let count = |tx: &mut Tx| tx.count("way.tag", wanted.clone());
        assert_eq!(count(tx)?, 2);
        let savepoint = tx.savepoint();
        tx.set("way.tag", secret, "name", "나")?;
        assert_eq!(count(tx)?, 1);
        let third = tx.create("way.tag", vals! { "name" => "가" })?;
        assert_eq!(count(tx)?, 2);
        tx.delete("way.tag", &[third])?;
        assert_eq!(count(tx)?, 1);
        tx.rollback_to(savepoint)?;
        assert_eq!(count(tx)?, 2);
        let group = tx.xid("group/way.clerk")?;
        let vals = vals! { "name" => "점원", "login" => "clerk", "group_ids" => vec![group] };
        tx.create("res.users", vals)
    })
    .and_then(|clerk| {
        db.run(&Ctx::user(clerk), |tx| {
            let wanted = field("name").eq("가");
            assert_eq!(tx.count("way.tag", wanted.clone())?, 1);
            assert_eq!(tx.sudo(|tx| tx.count("way.tag", wanted.clone()))?, 2);
            assert_eq!(tx.count("way.tag", wanted)?, 1);
            Ok(())
        })
    })
    .unwrap();
}

#[test]
#[ignore = "takes a minute"]
fn a_lot_of_searches() {
    for seed in 100..=400 {
        play(seed, 60);
    }
}
