//! How far the work is, who says it, and the hours.

use crate::setup::*;
use app_job::progress::{self, MODEL, STEP, Said};
use app_job::time::{GRADE, MODEL as TIME, RATE};
use app_job::{MANAGER, OWNER, USER};
use mbase::{Error, Res};
use mkernel::*;

fn person(tx: &mut Tx, login: &str, group: &str) -> Res<i64> {
    let group = tx.find("res.groups", field("code").eq(group))?.unwrap();
    let vals = vals! {
        "name" => login, "login" => login, "password" => "x", "group_ids" => vec![group],
    };
    tx.create("res.users", vals)
}

struct Staff {
    chief: Ctx,
    member: Ctx,
    other: Ctx,
    boss: Ctx,
    member_id: i64,
    job: i64,
    own: [i64; 3],
}

/// 설계 is counted in drawings, 제작 in steps, and the chief says how far 설치 is.
fn office() -> Res<(Db, Staff)> {
    let mut db = db()?;
    let staff = step(&mut db, |tx| {
        let chief = person(tx, "chief", OWNER)?;
        let member = person(tx, "member", USER)?;
        let vals = vals! {
            "name" => "비밀 설비", "user_id" => chief, "member_ids" => vec![member],
        };
        let job = tx.create(JOB, vals)?;
        let own = [
            part(tx, job, "설계")?,
            part(tx, job, "제작")?,
            part(tx, job, "설치")?,
        ];
        let vals = vals! { "way" => "quantity", "goal" => 30, "goal_unit" => "장" };
        tx.write(ELEMENT, &[own[0]], vals)?;
        let steps = [("절단", 30), ("용접", 50), ("도장", 20)];
        let steps: Vec<Cmd> = steps
            .iter()
            .map(|(name, share)| Cmd::Create(vals! { "name" => *name, "share" => *share }))
            .collect();
        let vals = vals! { "way" => "steps", "step_ids" => steps };
        tx.write(ELEMENT, &[own[1]], vals)?;
        Ok(Staff {
            chief: Ctx::user(chief),
            member: Ctx::user(member),
            other: Ctx::user(person(tx, "other", OWNER)?),
            boss: Ctx::user(person(tx, "boss", MANAGER)?),
            member_id: member,
            job,
            own,
        })
    })?;
    Ok((db, staff))
}

fn percent(db: &mut Db, element: i64) -> Res<String> {
    step(db, |tx| {
        Ok(tx.dec(ELEMENT, element, "percent")?.to_string())
    })
}

fn is_denied<T: std::fmt::Debug>(result: Res<T>) -> bool {
    matches!(result, Err(Error::Access(_) | Error::Invalid(_)))
}

#[test]
fn each_way_measures_as_it_says() -> Res<()> {
    let (mut db, staff) = office()?;
    let [draw, make, fit] = staff.own;
    db.run(&staff.member, |tx| {
        let args = vals! { "date" => day("2026-12-20"), "done" => 10 };
        tx.run_action(ELEMENT, "measure", &[draw], &args)?;
        Ok(())
    })?;
    // Never rounded up to what isn't there.
    assert_eq!(percent(&mut db, draw)?, "33.33");
    db.run(&staff.member, |tx| {
        let done = Said::Done(dec("29.9999"));
        progress::write(tx, draw, day("2026-12-21"), &done, "")?;
        assert_eq!(tx.dec(ELEMENT, draw, "percent")?, dec("99.99"));
        let words = refusal(tx.attempt(|tx| {
            progress::write(tx, draw, day("2026-12-22"), &Said::Done(dec("31")), "")
        }));
        assert!(words.contains("'할 수량'을 고치십시오"), "{words}");
        let steps = tx.links(ELEMENT, make, "step_ids")?;
        let mut rows = Vec::new();
        for (step, is_done) in steps.iter().zip([true, true, false]) {
            rows.push(Cmd::Create(vals! { "id" => *step, "is_done" => is_done }));
        }
        let args = vals! { "date" => day(TODAY), "steps" => rows };
        tx.run_action(ELEMENT, "measure", &[make], &args)?;
        assert_eq!(tx.dec(ELEMENT, make, "percent")?, dec("80"));
        let last = tx.links(ELEMENT, make, "progress_ids")?[0];
        assert_eq!(tx.text(MODEL, last, "what")?, "절단, 용접");
        // The way of another element isn't its own.
        assert!(is_denied(tx.attempt(|tx| {
            progress::write(tx, make, day(TODAY), &Said::Done(dec("1")), "")
        })));
        // Who only works on it doesn't say how far it is where nothing is counted.
        let words = refusal(tx.attempt(|tx| {
            progress::write(tx, fit, day(TODAY), &Said::Direct(dec("10")), "보기에")
        }));
        assert!(words.contains("책임자가 적습니다"), "{words}");
        Ok(())
    })?;
    db.run(&staff.chief, |tx| {
        let half = Said::Direct(dec("50"));
        let words = refusal(tx.attempt(|tx| progress::write(tx, fit, day(TODAY), &half, " ")));
        assert!(words.contains("'근거'"), "{words}");
        progress::write(tx, fit, day(TODAY), &half, "기초 끝")?;
        for (date, percent) in [("2026-12-25", "60"), (TODAY, "101"), (TODAY, "-1")] {
            let said = Said::Direct(dec(percent));
            assert!(is_denied(tx.attempt(|tx| progress::write(
                tx,
                fit,
                day(date),
                &said,
                "x"
            ))));
        }
        Ok(())
    })?;
    assert!(is_denied(db.run(&staff.other, |tx| {
        progress::write(tx, fit, day(TODAY), &Said::Direct(dec("9")), "x")
    })));
    db.run(&staff.boss, |tx| {
        progress::write(tx, fit, day(TODAY), &Said::Direct(dec("60")), "함께 봄")
    })?;
    assert_eq!(percent(&mut db, fit)?, "60");
    close(db)
}

/// Whoever writes a reading without the dialog keeps to the same rules.
#[test]
fn a_reading_says_only_what_was_counted() -> Res<()> {
    let (mut db, staff) = office()?;
    let [draw, make, fit] = staff.own;
    let steps = step(&mut db, |tx| tx.links(ELEMENT, make, "step_ids"))?;
    let chief = step(&mut db, |tx| {
        tx.find("res.users", field("login").eq("chief"))
    })?;
    let today = || vals! { "date" => day(TODAY), "note" => "봄" };
    let with = |more: Vals| {
        let mut vals = today();
        for (name, value) in more.iter() {
            vals.put(name, value.clone());
        }
        vals
    };
    let half = dec("50");
    let ways = [
        // The way of the element is another one.
        vals! { "element_id" => fit, "way" => "quantity", "percent" => half },
        vals! { "element_id" => fit, "way" => "steps", "percent" => half },
        vals! { "element_id" => fit, "way" => "direct", "percent" => half },
        vals! { "element_id" => draw, "way" => "direct", "percent" => half },
        // What was counted comes to something else.
        vals! { "element_id" => draw, "way" => "quantity", "done" => 3, "percent" => half, "what" => "3 / 30 장" },
        vals! { "element_id" => draw, "way" => "quantity", "done" => 15, "percent" => half, "what" => "30 / 30 장" },
        vals! { "element_id" => make, "way" => "steps", "step_ids" => vec![steps[0]], "percent" => half, "what" => "절단" },
        vals! { "element_id" => make, "way" => "steps", "percent" => 100 },
        // Somebody else has said it.
        vals! {
            "element_id" => draw, "way" => "quantity", "done" => 15, "percent" => half, "what" => "15 / 30 장",
            "by_id" => chief,
        },
    ];
    for (at, way) in ways.iter().enumerate() {
        let vals = with(way.clone());
        let tried = db.run(&staff.member, |tx| tx.create(MODEL, vals.clone()));
        assert!(is_denied(tried), "{at}");
    }
    // The chief has to keep to the way of the element too.
    for way in [&ways[0], &ways[3], &ways[4], &ways[7]] {
        let vals = with(way.clone());
        assert!(is_denied(
            db.run(&staff.chief, |tx| tx.create(MODEL, vals.clone()))
        ));
    }
    let vals = with(
        vals! { "element_id" => draw, "way" => "quantity", "done" => 15, "percent" => half, "what" => "15 / 30 장" },
    );
    db.run(&staff.member, |tx| tx.create(MODEL, vals.clone()))?;
    // As many digits as there can be.
    db.run(&staff.member, |tx| {
        progress::write(tx, draw, day(TODAY), &Said::Done(dec("20.123456")), "")
    })?;
    assert_eq!(percent(&mut db, draw)?, "67.07");
    close(db)
}

/// The dates come from the readings, and the readings stay.
#[test]
fn readings_stay_and_say_when_it_was_finished() -> Res<()> {
    let (mut db, staff) = office()?;
    let fit = staff.own[2];
    db.run(&staff.chief, |tx| {
        for (date, percent) in [
            ("2026-12-10", "0"),
            ("2026-12-12", "30"),
            ("2026-12-15", "100"),
            ("2026-12-16", "90"),
            ("2026-12-18", "100"),
            ("2026-12-20", "100"),
        ] {
            let said = Said::Direct(dec(percent));
            progress::write(tx, fit, day(date), &said, "봄")?;
        }
        assert_eq!(tx.date(ELEMENT, fit, "begun_on")?, Some(day("2026-12-12")));
        assert_eq!(
            tx.date(ELEMENT, fit, "finished_on")?,
            Some(day("2026-12-18"))
        );
        assert_eq!(
            tx.date(ELEMENT, fit, "measured_on")?,
            Some(day("2026-12-20"))
        );
        // The later word on the same day holds.
        progress::write(
            tx,
            fit,
            day("2026-12-20"),
            &Said::Direct(dec("95")),
            "다시 봄",
        )?;
        assert_eq!(tx.dec(ELEMENT, fit, "percent")?, dec("95"));
        assert_eq!(tx.date(ELEMENT, fit, "finished_on")?, None);
        let last = tx.links(ELEMENT, fit, "progress_ids")?[0];
        assert!(is_denied(
            tx.attempt(|tx| tx.set(MODEL, last, "percent", 100))
        ));
        Ok(())
    })?;
    let last = step(&mut db, |tx| {
        let last = tx.links(ELEMENT, fit, "progress_ids")?[0];
        assert!(
            tx.attempt(|tx| tx.set(MODEL, last, "percent", 100))
                .is_err()
        );
        Ok(last)
    })?;
    assert!(is_denied(
        db.run(&staff.member, |tx| tx.delete(MODEL, &[last]))
    ));
    db.run(&staff.chief, |tx| tx.delete(MODEL, &[last]))?;
    assert_eq!(percent(&mut db, fit)?, "100");
    close(db)
}

#[test]
fn only_the_lowest_are_measured_and_are_not_split_then() -> Res<()> {
    let (mut db, staff) = office()?;
    let fit = staff.own[2];
    step(&mut db, |tx| {
        let below = |tx: &mut Tx| {
            let vals = vals! { "name" => "아래", "job_id" => staff.job, "parent_id" => fit };
            tx.create(ELEMENT, vals)
        };
        let half = Said::Direct(dec("50"));
        tx.attempt(|tx| {
            below(tx)?;
            let words = refusal(tx.attempt(|tx| progress::write(tx, fit, day(TODAY), &half, "봄")));
            assert!(words.contains("맨 아래 작업에만"), "{words}");
            Err::<(), Error>(Error::Invalid("back".to_string()))
        })
        .unwrap_err();
        progress::write(tx, fit, day(TODAY), &half, "봄")?;
        assert!(tx.attempt(below).is_err());
        // The shares have to make a whole.
        let step = tx.find(STEP, Domain::All)?.unwrap();
        tx.set(STEP, step, "share", 20)?;
        let words =
            refusal(tx.attempt(|tx| {
                progress::write(tx, staff.own[1], day(TODAY), &Said::Steps(vec![]), "")
            }));
        assert!(words.contains("지금은 90"), "{words}");
        // A finished project takes neither.
        tx.run_action(JOB, "finish", &[staff.job], &Vals::new())?;
        assert!(
            tx.attempt(|tx| progress::write(tx, fit, day(TODAY), &half, "봄"))
                .is_err()
        );
        Ok(())
    })?;
    close(db)
}

fn grades(tx: &mut Tx, user: i64) -> Res<i64> {
    let rates = vec![
        Cmd::Create(vals! { "date" => day("2026-01-01"), "amount" => 40_000 }),
        Cmd::Create(vals! { "date" => day("2026-12-15"), "amount" => 50_000 }),
    ];
    let vals = vals! { "name" => "과장", "user_ids" => vec![user], "rate_ids" => rates };
    tx.create(GRADE, vals)
}

#[test]
fn an_hour_keeps_the_rate_of_its_day() -> Res<()> {
    let (mut db, staff) = office()?;
    let fit = staff.own[2];
    let entry = |date: &str, hours: &str| {
        vals! { "element_id" => fit, "date" => day(date), "hours" => dec(hours) }
    };
    let words = refusal(db.run(&staff.member, |tx| tx.create(TIME, entry(TODAY, "1"))));
    assert!(words.contains("직급이 정해지지"), "{words}");
    let grade = step(&mut db, |tx| grades(tx, staff.member_id))?;
    let (old, new) = db.run(&staff.member, |tx| {
        let old = tx.create(TIME, entry("2026-12-14", "8"))?;
        let new = tx.create(TIME, entry("2026-12-15", "2.5"))?;
        // What it comes to is nothing for them.
        for name in ["rate", "cost", "grade_id"] {
            assert!(!tx.may_see(TIME, name)?, "{name}");
        }
        for (date, hours) in [
            ("2026-12-14", "16.5"),
            ("2026-12-25", "1"),
            (TODAY, "0"),
            ("2025-12-31", "1"),
        ] {
            assert!(
                is_denied(tx.attempt(|tx| tx.create(TIME, entry(date, hours)))),
                "{date}"
            );
        }
        Ok((old, new))
    })?;
    step(&mut db, |tx| {
        assert_eq!(tx.dec(TIME, old, "cost")?, dec("320000"));
        assert_eq!(tx.dec(TIME, new, "cost")?, dec("125000"));
        for rate in tx.links(GRADE, grade, "rate_ids")? {
            tx.set(RATE, rate, "amount", 99_000)?;
        }
        assert_eq!(tx.dec(TIME, old, "cost")?, dec("320000"));
        // More hours at the same rate.
        tx.set(TIME, old, "hours", 4)?;
        assert_eq!(tx.dec(TIME, old, "cost")?, dec("160000"));
        let row = tx.find(COST, field("element_id").eq(fit))?.unwrap();
        assert_eq!(tx.dec(COST, row, "labour")?, dec("285000"));
        assert_eq!(tx.dec(COST, row, "spent")?, dec("0"));
        // One grade for each person.
        let vals = vals! { "name" => "부장", "user_ids" => vec![staff.member_id] };
        assert!(tx.attempt(|tx| tx.create(GRADE, vals)).is_err());
        Ok(())
    })?;
    // Neither the member nor another chief sees or changes what isn't theirs, and nobody writes for the member.
    db.run(&staff.member, |tx| {
        assert!(is_denied(tx.attempt(|tx| {
            let vals = vals! { "element_id" => fit, "hours" => 1, "user_id" => None::<i64> };
            tx.create(TIME, vals)
        })));
        assert!(
            tx.search(GRADE, Domain::All)
                .map_or(true, |all| all.is_empty())
        );
        Ok(())
    })?;
    db.run(&staff.other, |tx| {
        assert!(tx.search(TIME, Domain::All)?.is_empty());
        assert!(tx.search(MODEL, Domain::All)?.is_empty());
        Ok(())
    })?;
    db.run(&staff.chief, |tx| {
        assert_eq!(tx.search(TIME, Domain::All)?.len(), 2);
        assert_eq!(tx.dec(TIME, new, "cost")?, dec("125000"));
        tx.delete(TIME, &[new])
    })?;
    // What a finished project has cost stays, until it is opened again.
    let said = db.run(&staff.chief, |tx| {
        progress::write(tx, fit, day(TODAY), &Said::Direct(dec("100")), "끝")
    })?;
    step(&mut db, |tx| {
        tx.run_action(JOB, "finish", &[staff.job], &Vals::new())
    })?;
    for own in [&staff.member, &staff.chief, &staff.boss] {
        db.run(own, |tx| {
            for vals in [vals! { "hours" => 1 }, vals! { "note" => "x" }] {
                let tried = tx.attempt(|tx| tx.write(TIME, &[old], vals.clone()));
                assert!(is_denied(tried.clone()), "{tried:?}");
            }
            assert!(is_denied(tx.attempt(|tx| tx.delete(TIME, &[old]))));
            assert!(is_denied(tx.attempt(|tx| tx.delete(MODEL, &[said]))));
            assert!(is_denied(tx.attempt(|tx| app_job::outlook::say(
                tx,
                fit,
                Some(dec("1")),
                "x"
            ))));
            Ok(())
        })?;
    }
    step(&mut db, |tx| {
        let words = refusal(tx.attempt(|tx| tx.set(TIME, old, "hours", 1)));
        assert!(words.contains("준공한 프로젝트"), "{words}");
        tx.run_action(JOB, "reopen", &[staff.job], &Vals::new())?;
        tx.set(TIME, old, "hours", 1)
    })?;
    close(db)
}
