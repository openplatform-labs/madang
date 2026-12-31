//! A budget that is approved stays as it is, and what comes later is added to it.

use crate::setup::*;
use app_job::{MANAGER, OWNER, budget};
use mbase::{Error, Res};
use mkernel::*;
use mui::testing::{Browser, open, user};

/// The four pieces of the design, with their first budgets of 80,000,000 in all.
fn works(tx: &mut Tx) -> Res<(i64, [i64; 4], i64)> {
    let job = job(tx, "설비 납품")?;
    let own = [
        part(tx, job, "자재")?,
        part(tx, job, "외주")?,
        part(tx, job, "설치")?,
        part(tx, job, "시운전")?,
    ];
    let first = approved(
        tx,
        "",
        &[
            (own[0], "30000000"),
            (own[1], "25000000"),
            (own[2], "15000000"),
            (own[3], "10000000"),
        ],
    )?;
    Ok((job, own, first))
}

#[test]
fn a_change_is_added_and_the_first_stays() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let (job, own, first) = works(tx)?;
        assert_eq!(left(tx, own[1])?.0, "25000000");
        let words = refusal(tx.attempt(|tx| approved(tx, " ", &[(own[1], "1000000")])));
        assert!(words.contains("'바꾸는 까닭'"), "{words}");
        let more = budget(
            tx,
            "외주비가 올랐습니다",
            &[(own[1], "1000000"), (own[0], "-1000000")],
        )?;
        budget::ask(tx, more)?;
        // Until it is approved nothing changes.
        assert_eq!(left(tx, own[1])?.0, "25000000");
        budget::approve(tx, more)?;
        assert_eq!(left(tx, own[1])?.0, "26000000");
        assert_eq!(left(tx, own[0])?.0, "29000000");
        assert_eq!(tx.dec(BUDGET, first, "total")?, dec("80000000"));
        assert!(tx.text(BUDGET, first, "label")?.ends_with("첫 예산"));
        assert!(tx.text(BUDGET, more, "label")?.ends_with("변경 1차"));
        let shares = tx.links(BUDGET, more, "line_ids")?;
        assert_eq!(tx.dec(SHARE, shares[0], "before")?, dec("25000000"));
        let row = tx.find(
            COST,
            field("job_id").eq(job).and(field("is_total").eq(true)),
        )?;
        assert_eq!(tx.dec(COST, row.unwrap(), "budget")?, dec("80000000"));
        // Nobody can take away more than there is.
        let words = refusal(tx.attempt(|tx| approved(tx, "줄임", &[(own[3], "-10000001")])));
        assert!(words.contains("0보다 작아집니다"), "{words}");
        Ok(())
    })?;
    close(db)
}

/// All of it also with the rights of the program, which has every right there is.
#[test]
fn no_way_changes_an_approved_budget() -> Res<()> {
    let mut db = db()?;
    let (job, own, first) = step(&mut db, works)?;
    let share = step(&mut db, |tx| Ok(tx.links(BUDGET, first, "line_ids")?[0]))?;
    let other = step(&mut db, |tx| crate::setup::job(tx, "다른 일"))?;
    type Way = Box<dyn Fn(&mut Tx) -> Res<()>>;
    let set = |name: &'static str, value: Value| -> Way {
        Box::new(move |tx| tx.set(BUDGET, first, name, value.clone()))
    };
    let set_share = |name: &'static str, value: Value| -> Way {
        Box::new(move |tx| tx.set(SHARE, share, name, value.clone()))
    };
    let ways: Vec<(&str, Way)> = vec![
        ("state", set("state", "draft".into())),
        ("waiting", set("state", "waiting".into())),
        ("reason", set("reason", "x".into())),
        ("turn", set("turn", 3.into())),
        ("job", set("job_id", Value::Ref(other))),
        ("by", set("approved_by_id", Value::Null)),
        ("on", set("approved_on", Value::Null)),
        ("seal", set("seal", "".into())),
        ("other seal", set("seal", "abc".into())),
        ("amount", set_share("amount", dec("1").into())),
        ("element", set_share("element_id", Value::Ref(own[1]))),
        ("note", set_share("note", "x".into())),
        ("line gone", Box::new(move |tx| tx.delete(SHARE, &[share]))),
        ("gone", Box::new(move |tx| tx.delete(BUDGET, &[first]))),
        ("job gone", Box::new(move |tx| tx.delete(JOB, &[job]))),
        (
            "one more line",
            Box::new(move |tx| {
                let vals = vals! { "budget_id" => first, "element_id" => own[0], "amount" => 5 };
                tx.create(SHARE, vals).map(|_| ())
            }),
        ),
        (
            "all at once",
            Box::new(move |tx| {
                let vals = vals! {
                    "state" => "draft", "seal" => "", "approved_on" => Value::Null,
                    "approved_by_id" => Value::Null,
                };
                tx.write(BUDGET, &[first], vals)
            }),
        ),
        (
            "together with a line",
            Box::new(move |tx| {
                let line = Cmd::Update(share, vals! { "amount" => 7 });
                let vals = vals! { "state" => "draft", "seal" => "", "line_ids" => vec![line] };
                tx.write(BUDGET, &[first], vals)
            }),
        ),
        (
            "back",
            Box::new(move |tx| {
                tx.run_action(BUDGET, "back", &[first], &Vals::new())
                    .map(|_| ())
            }),
        ),
        ("ask", Box::new(move |tx| budget::ask(tx, first))),
        ("approve", Box::new(move |tx| budget::approve(tx, first))),
    ];
    for (name, way) in &ways {
        assert!(step(&mut db, |tx| way(tx)).is_err(), "{name}");
    }
    step(&mut db, |tx| {
        assert_eq!(tx.dec(BUDGET, first, "total")?, dec("80000000"));
        assert_eq!(tx.text(BUDGET, first, "state")?, "approved");
        // Nor is one made that nobody approved.
        let vals = vals! { "job_id" => job, "state" => "approved" };
        assert!(tx.attempt(|tx| tx.create(BUDGET, vals)).is_err());
        let next = budget(tx, "더", &[(own[0], "1")])?;
        assert!(
            tx.attempt(|tx| tx.set(BUDGET, next, "state", "approved"))
                .is_err()
        );
        tx.delete(BUDGET, &[next])
    })?;
    close(db)
}

/// The one who approves sees what they were asked for.
#[test]
fn what_waits_is_not_changed() -> Res<()> {
    let mut db = db()?;
    let (own, made) = step(&mut db, |tx| {
        let (own, _) = setup(tx)?;
        let made = budget(tx, "", &[(own, "1000")])?;
        budget::ask(tx, made)?;
        Ok((own, made))
    })?;
    let words = refusal(step(&mut db, |tx| {
        let line = tx.links(BUDGET, made, "line_ids")?[0];
        tx.set(SHARE, line, "amount", 9000)
    }));
    assert!(words.contains("'다시 작성'"), "{words}");
    step(&mut db, |tx| {
        tx.run_action(BUDGET, "back", &[made], &vals! { "reason" => "너무 많음" })?;
        let line = tx.links(BUDGET, made, "line_ids")?[0];
        tx.set(SHARE, line, "amount", 900)?;
        tx.run_action(BUDGET, "ask", &[made], &Vals::new())?;
        tx.run_action(BUDGET, "approve", &[made], &Vals::new())?;
        assert_eq!(left(tx, own)?, ("900".into(), "900".into(), false));
        // A piece with a budget is not split any more.
        let job = tx.link(ELEMENT, own, "job_id")?;
        let vals = vals! { "name" => "더 잘게", "job_id" => job, "parent_id" => own };
        assert!(tx.attempt(|tx| tx.create(ELEMENT, vals)).is_err());
        Ok(())
    })?;
    close(db)
}

/// The button makes a line for each piece, and those that stay empty are in nobody's way.
#[test]
fn planning_begins_with_all_pieces() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let (one, _) = setup(tx)?;
        let two = beside(tx, one)?;
        let job = tx.link(ELEMENT, one, "job_id")?.unwrap();
        let plan = |tx: &mut Tx| match tx.run_action(JOB, "plan", &[job], &Vals::new())? {
            Outcome::Open { model, id } if model == BUDGET => Ok(id),
            other => Err(Error::Bug(format!("{other:?}"))),
        };
        let made = plan(tx)?;
        assert_eq!(plan(tx)?, made);
        let lines = tx.links(BUDGET, made, "line_ids")?;
        assert_eq!(lines.len(), 2);
        let vals = vals! { "name" => "아래", "job_id" => job, "parent_id" => two };
        tx.create(ELEMENT, vals)?;
        let words = refusal(tx.attempt(|tx| budget::ask(tx, made)));
        assert!(words.contains("금액을 적으십시오"), "{words}");
        tx.set(SHARE, lines[0], "amount", 100)?;
        budget::ask(tx, made)?;
        assert_eq!(tx.links(BUDGET, made, "line_ids")?, vec![lines[0]]);
        tx.run_action(JOB, "finish", &[job], &Vals::new())?;
        assert!(tx.attempt(|tx| budget::approve(tx, made)).is_err());
        Ok(())
    })?;
    close(db)
}

/// The one in charge writes it and the manager approves it. Nobody else knows of it.
#[test]
fn the_manager_approves() -> Res<()> {
    let app = open(&MODULES)?;
    let chief = user(&app, "chief", &[OWNER])?;
    let other = user(&app, "other", &[OWNER])?;
    let boss = user(&app, "boss", &[MANAGER])?;
    let buyer = user(&app, "buyer", &[app_purchase::USER])?;
    let made = app.run(&Ctx::user(chief), |tx| {
        let job = tx.create(JOB, vals! { "name" => "설비 납품" })?;
        let own = part(tx, job, "제작")?;
        let made = budget(tx, "", &[(own, "7654321")])?;
        tx.run_action(BUDGET, "ask", &[made], &Vals::new())?;
        Ok(made)
    })?;
    for who in [chief, other, buyer] {
        let press = |tx: &mut Tx| tx.run_action(BUDGET, "approve", &[made], &Vals::new());
        assert!(app.run(&Ctx::user(who), press).is_err());
    }
    for who in [other, buyer] {
        let read = |tx: &mut Tx| tx.dec(BUDGET, made, "total");
        assert!(app.run(&Ctx::user(who), read).is_err());
        let count = |tx: &mut Tx| tx.count(SHARE, Domain::All);
        assert_eq!(app.run(&Ctx::user(who), count).unwrap_or(0), 0);
    }
    let mut desk = Browser::of(&app, boss)?;
    desk.visit("home")?;
    let page = format!("{:?}", desk.data("main", "")).replace(',', "");
    assert!(page.contains("7654321"), "{page}");
    desk.visit(&format!("form/job.budget/{made}"))?;
    app.run(&Ctx::user(boss), |tx| {
        tx.run_action(BUDGET, "approve", &[made], &Vals::new())?;
        assert_eq!(tx.link(BUDGET, made, "approved_by_id")?, Some(boss));
        Ok(())
    })?;
    // It is closed for the manager as well.
    let again = |tx: &mut Tx| tx.set(BUDGET, made, "reason", "x");
    assert!(app.run(&Ctx::user(boss), again).is_err());
    Ok(())
}

/// A line stays in its budget: taking it out would change what waits or what is approved without touching it.
#[test]
fn a_line_stays_in_its_budget() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let (_, own, first) = works(tx)?;
        let waiting = budget(tx, "외주비가 올랐습니다", &[(own[1], "1000000")])?;
        budget::ask(tx, waiting)?;
        let draft = budget(tx, "자재비가 올랐습니다", &[(own[0], "2000000")])?;
        for from in [first, waiting, draft] {
            let line = tx.links(BUDGET, from, "line_ids")?[0];
            for to in [first, waiting, draft] {
                if from == to {
                    continue;
                }
                let words = refusal(tx.attempt(|tx| tx.set(SHARE, line, "budget_id", to)));
                assert!(words.contains("다른 예산으로 옮길 수 없습니다"), "{words}");
            }
        }
        assert_eq!(tx.dec(BUDGET, first, "total")?, dec("80000000"));
        assert_eq!(tx.dec(BUDGET, waiting, "total")?, dec("1000000"));
        Ok(())
    })
}
