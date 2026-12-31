//! Where a project will end: the table of the plan, what somebody knows better, and the figures of a day that is over.

use crate::setup::*;
use app_account::entry;
use app_job::progress::{self, Said};
use app_job::{OF, outlook, snapshot};
use mbase::{Date, DateTime, Dec, Res};
use mkernel::*;

const TIME: &str = app_job::time::MODEL;
const RECORD: &str = snapshot::MODEL;
const RECORD_LINE: &str = snapshot::LINE;

/// The table in the first chapter of the plan: 자재, 제작 외주, 설치, 시운전과 경비.
struct Plan {
    job: i64,
    own: [i64; 4],
    shop: i64,
    work: i64,
}

fn spend(tx: &mut Tx, element: i64, amount: i64, date: Date) -> Res<i64> {
    let made = by_hand(tx, element)?;
    for line in tx.links(MOVE, made, "line_ids")? {
        let side = if tx.dec(ITEM, line, "debit")?.is_zero() {
            "credit"
        } else {
            "debit"
        };
        tx.set(ITEM, line, side, amount)?;
    }
    tx.set(MOVE, made, "date", date)?;
    entry::post(tx, &[made])?;
    Ok(made)
}

/// Hours of people whose names nobody writes down.
fn hours(tx: &mut Tx, element: i64, grade: i64, hours: i64, date: Date) -> Res<i64> {
    let vals = vals! {
        "element_id" => element, "user_id" => None::<i64>, "grade_id" => grade, "hours" => hours,
        "date" => date,
    };
    tx.create(TIME, vals)
}

fn grade(tx: &mut Tx, name: &str, since: Date, amount: i64) -> Res<i64> {
    let rate = Cmd::Create(vals! { "date" => since, "amount" => amount });
    let vals = vals! { "name" => name, "rate_ids" => vec![rate] };
    tx.create(app_job::time::GRADE, vals)
}

fn say(tx: &mut Tx, element: i64, percent: &str) -> Res<()> {
    let today = tx.today();
    progress::write(
        tx,
        element,
        today,
        &Said::Direct(dec(percent)),
        "현장에서 봄",
    )?;
    Ok(())
}

fn plan(tx: &mut Tx) -> Res<Plan> {
    let today = tx.today();
    let job = job(tx, "포장 설비")?;
    let own = [
        part(tx, job, "자재")?,
        part(tx, job, "제작 외주")?,
        part(tx, job, "설치")?,
        part(tx, job, "시운전과 경비")?,
    ];
    let shares = ["30000000", "25000000", "15000000", "10000000"];
    let shares: Vec<(i64, &str)> = own.iter().copied().zip(shares).collect();
    approved(tx, "", &shares)?;
    let customer = vendor(tx, "모의고객")?;
    let whole = service(tx, "포장 설비")?;
    let line = Cmd::Create(vals! {
        "product_id" => whole, "quantity" => 1, "unit_price" => 100_000_000,
        "invoice_rule" => "amount", OF => own[0],
    });
    let vals = vals! {
        "partner_id" => customer, "user_id" => None::<i64>, "line_ids" => vec![line],
    };
    let order = tx.create("sale.order", vals)?;
    app_sale::order::confirm(tx, order)?;
    let shop = vendor(tx, "가온제작")?;
    let vals = vals! { "name" => "제작", "type" => "service", "purchase_basis" => "amount" };
    let work = tx.create("product.product", vals)?;
    spend(tx, own[0], 28_000_000, today)?;
    let order = buy(tx, shop, own[1], &[(work, "1", "26000000")])?;
    let bill = create_part(tx, order, 10_000_000)?;
    entry::post(tx, &[bill])?;
    let fitter = grade(tx, "기능공", day("2026-01-01"), 40_000)?;
    hours(tx, own[2], fitter, 100, today)?;
    spend(tx, own[3], 1_000_000, today)?;
    for (element, percent) in own.iter().zip(["100", "40", "20", "10"]) {
        say(tx, *element, percent)?;
    }
    Ok(Plan {
        job,
        own,
        shop,
        work,
    })
}

fn create_part(tx: &mut Tx, order: i64, amount: i64) -> Res<i64> {
    let today = tx.today();
    let made = app_purchase::bill::create(
        tx,
        &[order],
        app_purchase::bill::What::Owed,
        Some(today),
        "",
    )?[0];
    let item = tx.links(MOVE, made, "item_ids")?[0];
    tx.set(ITEM, item, "unit_price", amount)?;
    Ok(made)
}

/// Budget, promised, spent in the ledger, labour, progress, earned, and what it will have cost. An empty one is "-".
const SHOWN: [&str; 7] = [
    "budget", "promised", "spent", "labour", "percent", "earned", "final",
];

fn shown(tx: &mut Tx, model: &str, row: i64, names: &[&str]) -> Res<String> {
    let mut found = Vec::new();
    for name in names {
        let is_known = match *name {
            "percent" if model != RECORD => tx.flag(model, row, "is_weighed")?,
            "rest" | "final" if model != RECORD => tx.flag(model, row, "is_foreseen")?,
            _ => true,
        };
        if !is_known {
            found.push("-".to_string());
            continue;
        }
        found.push(match tx.get(model, row, name)? {
            Value::Dec(value) => value.to_string(),
            Value::Null => "-".to_string(),
            other => format!("{other:?}"),
        });
    }
    Ok(found.join(" "))
}

fn row(tx: &mut Tx, element: i64) -> Res<i64> {
    Ok(tx.find(COST, field("element_id").eq(element))?.unwrap())
}

fn total(tx: &mut Tx, job: i64) -> Res<i64> {
    Ok(tx.link(JOB, job, "total_id")?.unwrap())
}

const TABLE: [&str; 5] = [
    "30000000 0 28000000 0 100 30000000 28000000",
    "25000000 16000000 10000000 0 40 10000000 26000000",
    "15000000 0 0 4000000 20 3000000 15000000",
    "10000000 0 1000000 0 10 1000000 10000000",
    "80000000 16000000 39000000 4000000 55 44000000 79000000",
];

#[test]
fn the_table_of_the_plan_comes_out() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let plan = plan(tx)?;
        let mut rows = Vec::new();
        for element in plan.own {
            rows.push(row(tx, element)?);
        }
        let all = total(tx, plan.job)?;
        rows.push(all);
        for (row, wanted) in rows.into_iter().zip(TABLE) {
            assert_eq!(shown(tx, COST, row, &SHOWN)?, wanted);
        }
        assert_eq!(
            shown(tx, COST, all, &["contract", "profit"])?,
            "100000000 21000000"
        );
        // An element may be named by a contract that pays for the others too, so it has no profit of its own.
        let first = row(tx, plan.own[0])?;
        assert_eq!(shown(tx, COST, first, &["profit"])?, "0");
        Ok(())
    })?;
    close(db)
}

/// The labour counts against the budget like everything else.
#[test]
fn hours_use_up_the_budget() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let plan = plan(tx)?;
        rule(tx, "block")?;
        // 15,000,000 without the 4,000,000 of labour.
        let fits = buy(tx, plan.shop, plan.own[2], &[(plan.work, "1", "11000000")])?;
        assert_eq!(tx.text(ORDER, fits, "state")?, "confirmed");
        let much = draft_order(tx, plan.shop, plan.own[2], &[(plan.work, "1", "1")])?;
        assert!(
            tx.attempt(|tx| confirm(tx, much))
                .map_or(true, |done| !done)
        );
        Ok(())
    })?;
    close(db)
}

#[test]
fn somebody_may_know_better_than_the_budget() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let plan = plan(tx)?;
        let fit = plan.own[2];
        let line = row(tx, fit)?;
        let names = ["rest", "final"];
        assert_eq!(shown(tx, COST, line, &names)?, "11000000 15000000");
        let words = refusal(tx.attempt(|tx| outlook::say(tx, fit, Some(dec("9000000")), " ")));
        assert!(words.contains("'까닭'"), "{words}");
        tx.run_action(
            COST,
            "expect",
            &[line],
            &vals! { "rest" => dec("9000000"), "note" => "사람을 덜 씁니다" },
        )?;
        assert_eq!(shown(tx, COST, line, &names)?, "9000000 13000000");
        assert!(tx.flag(COST, line, "is_said")?);
        // What is ordered now was in it.
        buy(tx, plan.shop, fit, &[(plan.work, "1", "2000000")])?;
        assert_eq!(shown(tx, COST, line, &names)?, "7000000 13000000");
        // More than anybody expected: nothing is left to come, and the end moves.
        buy(tx, plan.shop, fit, &[(plan.work, "1", "8000000")])?;
        assert_eq!(shown(tx, COST, line, &names)?, "0 14000000");
        tx.run_action(COST, "reckon", &[line], &Vals::new())?;
        assert_eq!(shown(tx, COST, line, &names)?, "1000000 15000000");
        assert!(!tx.flag(COST, line, "is_said")?);
        // What is finished costs nothing more, whatever was said.
        outlook::say(tx, fit, Some(dec("5")), "조금 더")?;
        say(tx, fit, "100")?;
        assert_eq!(shown(tx, COST, line, &names)?, "0 14000000");
        // What was said stays.
        let said = tx.links(ELEMENT, fit, "outlook_ids")?[0];
        assert!(
            tx.attempt(|tx| tx.set(outlook::MODEL, said, "rest", dec("1")))
                .is_err()
        );
        assert!(tx.attempt(|tx| tx.delete(outlook::MODEL, &[said])).is_err());
        Ok(())
    })?;
    close(db)
}

/// Where there is no budget nobody can say how much of the work is done in all, or what is still to come.
#[test]
fn what_nobody_can_say_stays_empty() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let (own, _) = setup(tx)?;
        let other = beside(tx, own)?;
        spend(tx, own, 500, day(TODAY))?;
        say(tx, own, "50")?;
        let job = tx.link(ELEMENT, own, "job_id")?.unwrap();
        let line = row(tx, own)?;
        let names = ["percent", "earned", "rest", "final", "profit"];
        assert_eq!(shown(tx, COST, line, &names)?, "50 0 - - 0");
        let all = total(tx, job)?;
        assert_eq!(shown(tx, COST, all, &names)?, "- 0 - - 0");
        // One of them is finished, and the other one is still unknown.
        say(tx, own, "100")?;
        assert_eq!(shown(tx, COST, line, &names)?, "100 0 0 500 0");
        assert_eq!(shown(tx, COST, all, &names)?, "- 0 - - 0");
        outlook::say(tx, other, Some(dec("300")), "어림")?;
        assert_eq!(shown(tx, COST, all, &names)?, "- 0 300 800 0");
        Ok(())
    })?;
    close(db)
}

fn at(db: &Db, text: &str) -> Res<()> {
    // Noon, so that no time zone changes the day.
    let zone = 9 * 3600;
    let days = i64::from(day(text).days_since(day("1970-01-01")));
    let secs = days.saturating_mul(86_400).saturating_add(43_200 - zone);
    db.clock().set(DateTime::from_secs(secs)?);
    Ok(())
}

fn all_lines(tx: &mut Tx, record: i64) -> Res<Vec<String>> {
    let mut found = Vec::new();
    for line in tx.links(RECORD, record, "line_ids")? {
        found.push(shown(tx, RECORD_LINE, line, &SHOWN)?);
    }
    Ok(found)
}

/// The figures of the last month are the same whenever somebody asks for them.
#[test]
fn a_month_that_is_over_stays_as_it_was() -> Res<()> {
    let mut db = db()?;
    at(&db, "2026-11-30")?;
    let plan = step(&mut db, plan)?;
    at(&db, "2026-12-03")?;
    // What happens in December doesn't belong to November.
    let grade = step(&mut db, |tx| {
        let today = tx.today();
        assert!(
            tx.attempt(|tx| snapshot::record(tx, plan.job, today, ""))
                .is_err()
        );
        spend(tx, plan.own[3], 2_000_000, today)?;
        buy(tx, plan.shop, plan.own[2], &[(plan.work, "1", "3000000")])?;
        approved(tx, "더 듭니다", &[(plan.own[3], "5000000")])?;
        say(tx, plan.own[1], "70")?;
        outlook::say(tx, plan.own[2], Some(dec("1")), "거의 끝")?;
        let grade = tx.find(app_job::time::GRADE, Domain::All)?.unwrap();
        hours(tx, plan.own[2], grade, 8, today)?;
        // A bill for what was ordered in November.
        let order = tx.find(ORDER, field("line_ids").any(field(OF).eq(plan.own[1])))?;
        let bill = create_part(tx, order.unwrap(), 6_000_000)?;
        entry::post(tx, &[bill])?;
        Ok(grade)
    })?;
    let record = step(&mut db, |tx| {
        let made = snapshot::record(tx, plan.job, day("2026-11-30"), "11월")?;
        assert_eq!(all_lines(tx, made)?, TABLE);
        assert_eq!(
            shown(
                tx,
                RECORD,
                made,
                &["contract", "final", "profit", "percent"]
            )?,
            "100000000 79000000 21000000 55"
        );
        Ok(made)
    })?;
    at(&db, "2027-02-10")?;
    step(&mut db, |tx| {
        // An entry for November that comes late changes the books, and not what was told.
        spend(tx, plan.own[3], 700_000, day("2026-11-20"))?;
        assert_eq!(all_lines(tx, record)?, TABLE);
        // Nothing else is written for a day that is recorded.
        let late = day("2026-11-30");
        let words = refusal(tx.attempt(|tx| hours(tx, plan.own[2], grade, 1, late)));
        assert!(words.contains("이미 기록했습니다"), "{words}");
        let said = Said::Direct(dec("50"));
        let words =
            refusal(tx.attempt(|tx| progress::write(tx, plan.own[1], late, &said, "다시 봄")));
        assert!(words.contains("이미 기록했습니다"), "{words}");
        let old = tx.find(TIME, field("date").le(late))?.unwrap();
        assert!(tx.attempt(|tx| tx.set(TIME, old, "hours", 1)).is_err());
        assert!(
            tx.attempt(|tx| tx.set(TIME, old, "date", day("2026-12-05")))
                .is_err()
        );
        assert!(tx.attempt(|tx| tx.delete(TIME, &[old])).is_err());
        let old = tx.find(progress::MODEL, field("date").le(late))?.unwrap();
        assert!(tx.attempt(|tx| tx.delete(progress::MODEL, &[old])).is_err());
        assert!(
            tx.attempt(|tx| snapshot::record(tx, plan.job, day("2026-10-31"), ""))
                .is_err()
        );
        // The same day once more tells what the books say by now, beside the first.
        let again = snapshot::record(tx, plan.job, late, "늦은 전표")?;
        assert_ne!(all_lines(tx, again)?, TABLE);
        assert_eq!(all_lines(tx, record)?, TABLE);
        Ok(())
    })?;
    step(&mut db, |tx| {
        assert_eq!(all_lines(tx, record)?, TABLE);
        Ok(())
    })?;
    close(db)
}

#[test]
fn no_way_changes_a_record() -> Res<()> {
    let mut db = db()?;
    at(&db, "2026-11-30")?;
    let plan = step(&mut db, plan)?;
    at(&db, "2026-12-03")?;
    let record = step(&mut db, |tx| {
        snapshot::record(tx, plan.job, day("2026-11-30"), "")
    })?;
    let line = step(&mut db, |tx| Ok(tx.links(RECORD, record, "line_ids")?[0]))?;
    type Way = Box<dyn Fn(&mut Tx) -> Res<()>>;
    let ways: Vec<(&str, Way)> = vec![
        (
            "amount",
            Box::new(move |tx| tx.set(RECORD_LINE, line, "final", 1)),
        ),
        (
            "name",
            Box::new(move |tx| tx.set(RECORD_LINE, line, "name", "x")),
        ),
        (
            "date",
            Box::new(move |tx| tx.set(RECORD, record, "date", day("2026-12-01"))),
        ),
        (
            "seal",
            Box::new(move |tx| tx.set(RECORD, record, "seal", "")),
        ),
        (
            "note",
            Box::new(move |tx| tx.set(RECORD, record, "note", "x")),
        ),
        (
            "line gone",
            Box::new(move |tx| tx.delete(RECORD_LINE, &[line])),
        ),
        ("gone", Box::new(move |tx| tx.delete(RECORD, &[record]))),
        ("job gone", Box::new(move |tx| tx.delete(JOB, &[plan.job]))),
        (
            "one more line",
            Box::new(move |tx| {
                tx.create(
                    RECORD_LINE,
                    vals! { "snapshot_id" => record, "name" => "x" },
                )
                .map(|_| ())
            }),
        ),
        (
            "one without a seal",
            Box::new(move |tx| {
                let vals = vals! { "job_id" => plan.job, "date" => day("2026-12-01") };
                tx.create(RECORD, vals).map(|_| ())
            }),
        ),
    ];
    for (name, way) in &ways {
        assert!(step(&mut db, |tx| way(tx)).is_err(), "{name}");
    }
    close(db)
}

/// The claim starts with what is done: of the whole project if the whole contract stands on one element.
#[test]
fn a_claim_begins_with_the_progress() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let plan = plan(tx)?;
        let order = tx.find("sale.order", field("line_ids").any(field(OF).is_set()))?;
        let made = app_job::claim::open(tx, plan.job, order.unwrap())?;
        assert_eq!(
            tx.dec(app_job::claim::MODEL, made, "percent")?,
            Dec::from(55)
        );
        assert_eq!(
            tx.dec(app_job::claim::MODEL, made, "claimed")?,
            dec("55000000")
        );
        Ok(())
    })?;
    close(db)
}

/// A budget that was approved in the evening of the last day belongs to it, wherever the clock of the server stands.
#[test]
fn a_day_ends_at_midnight_here() -> Res<()> {
    let mut db = db()?;
    // 23:30 of November 30 in Seoul, and half an hour of the next day later.
    db.clock()
        .set(DateTime::parse("2026-11-30T14:30:00Z", mbase::Zone::UTC)?);
    let (job, own) = step(&mut db, |tx| {
        let (own, _) = setup(tx)?;
        approved(tx, "", &[(own, "100")])?;
        Ok((tx.link(ELEMENT, own, "job_id")?.unwrap(), own))
    })?;
    db.clock()
        .set(DateTime::parse("2026-11-30T15:30:00Z", mbase::Zone::UTC)?);
    step(&mut db, |tx| {
        approved(tx, "더", &[(own, "10")])?;
        let made = snapshot::record(tx, job, day("2026-11-30"), "")?;
        let line = tx.links(RECORD, made, "line_ids")?[0];
        assert_eq!(tx.dec(RECORD_LINE, line, "budget")?, dec("100"));
        assert_eq!(left(tx, own)?.0, "110");
        Ok(())
    })?;
    close(db)
}
