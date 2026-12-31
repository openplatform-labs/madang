//! What is late moves what comes after it, and a day that somebody has chosen stays.

use crate::setup::*;
use app_job::progress::{self, Said};
use app_job::schedule;
use mbase::Res;
use mkernel::*;

const LINK: &str = schedule::MODEL;

fn plan(tx: &mut Tx, id: i64, days: i64) -> Res<()> {
    tx.set(ELEMENT, id, "days", days)
}

fn link(tx: &mut Tx, before: i64, after: i64, lag: i64) -> Res<i64> {
    tx.create(
        LINK,
        vals! { "before_id" => before, "after_id" => after, "lag" => lag },
    )
}

fn dates(tx: &mut Tx, id: i64) -> Res<String> {
    let day = |tx: &mut Tx, name: &str| -> Res<String> {
        let date = tx.date(ELEMENT, id, name)?;
        Ok(date.map_or("-".to_string(), |date| {
            date.to_string().chars().skip(5).collect()
        }))
    };
    Ok(format!("{} {}", day(tx, "starts")?, day(tx, "ends")?))
}

/// 설계 10 days, 제작 5 days after it, 설치 3 days two days later, and 시운전 2 days on a chosen day. Today is 12-24.
fn works(tx: &mut Tx) -> Res<(i64, [i64; 4])> {
    let job = job(tx, "포장 설비")?;
    tx.set(JOB, job, "date", day("2026-12-20"))?;
    tx.set(JOB, job, "due", day("2027-01-31"))?;
    let own = [
        part(tx, job, "설계")?,
        part(tx, job, "제작")?,
        part(tx, job, "설치")?,
        part(tx, job, "시운전")?,
    ];
    for (id, days) in own.iter().zip([10, 5, 3, 2]) {
        plan(tx, *id, days)?;
    }
    link(tx, own[0], own[1], 0)?;
    link(tx, own[1], own[2], 2)?;
    link(tx, own[2], own[3], 0)?;
    tx.set(ELEMENT, own[3], "start_set", day("2027-01-20"))?;
    Ok((job, own))
}

#[test]
fn what_is_late_moves_the_rest_and_no_chosen_day() -> Res<()> {
    let mut db = db()?;
    let (job, own) = step(&mut db, |tx| {
        let (job, own) = works(tx)?;
        let all =
            |tx: &mut Tx| -> Res<Vec<String>> { own.iter().map(|id| dates(tx, *id)).collect() };
        assert_eq!(
            all(tx)?,
            ["12-20 12-29", "12-30 01-03", "01-06 01-08", "01-20 01-21"]
        );
        assert_eq!(tx.date(JOB, job, "ends")?, Some(day("2027-01-21")));
        assert!(!tx.flag(JOB, job, "is_late")?);
        // Ten days longer.
        plan(tx, own[0], 20)?;
        assert_eq!(
            all(tx)?,
            ["12-20 01-08", "01-09 01-13", "01-16 01-18", "01-20 01-21"]
        );
        assert!(!tx.flag(ELEMENT, own[3], "is_clash")?);
        // Longer than the chosen day allows: it is told, and the day stays.
        plan(tx, own[0], 25)?;
        assert_eq!(
            all(tx)?,
            ["12-20 01-13", "01-14 01-18", "01-21 01-23", "01-20 01-21"]
        );
        assert!(tx.flag(ELEMENT, own[3], "is_clash")?);
        assert_eq!(
            tx.date(ELEMENT, own[3], "start_set")?,
            Some(day("2027-01-20"))
        );
        plan(tx, own[0], 10)?;
        Ok((job, own))
    })?;
    // Nobody writes anything, and only the days go by: what should have ended on 12-29 is still open on 01-10.
    db.clock().set(mbase::DateTime::parse(
        "2027-01-10T03:00:00Z",
        mbase::Zone::UTC,
    )?);
    step(&mut db, |tx| {
        assert_eq!(dates(tx, own[0])?, "12-20 01-10");
        assert!(tx.flag(ELEMENT, own[0], "is_late")?);
        assert_eq!(dates(tx, own[1])?, "01-11 01-15");
        assert!(!tx.flag(ELEMENT, own[1], "is_late")?);
        assert_eq!(dates(tx, own[2])?, "01-18 01-20");
        assert_eq!(dates(tx, own[3])?, "01-20 01-21");
        assert_eq!(tx.search(ELEMENT, field("is_late").eq(true))?, vec![own[0]]);
        // It was finished on 01-05, and the rest comes nearer again.
        let done = Said::Direct(dec("100"));
        progress::write(tx, own[0], day("2027-01-05"), &done, "도면 승인")?;
        assert_eq!(dates(tx, own[0])?, "12-20 01-05");
        assert!(!tx.flag(ELEMENT, own[0], "is_late")?);
        // What has to come next is late now, too: it should have been done today.
        assert_eq!(dates(tx, own[1])?, "01-06 01-10");
        assert!(!tx.flag(JOB, job, "is_late")?);
        tx.set(JOB, job, "due", day("2027-01-20"))?;
        assert!(tx.flag(JOB, job, "is_late")?);
        Ok(())
    })?;
    close(db)
}

#[test]
fn an_element_lasts_as_long_as_those_below() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let job = job(tx, "포장 설비")?;
        tx.set(JOB, job, "date", day("2026-12-24"))?;
        let whole = part(tx, job, "제작")?;
        let mut below = Vec::new();
        for name in ["기계", "전장", "도장"] {
            let vals = vals! { "name" => name, "job_id" => job, "parent_id" => whole };
            below.push(tx.create(ELEMENT, vals)?);
        }
        assert_eq!(dates(tx, whole)?, "- -");
        plan(tx, below[0], 3)?;
        plan(tx, below[1], 5)?;
        link(tx, below[0], below[1], 0)?;
        assert_eq!(dates(tx, whole)?, "12-24 12-31");
        // Only the lowest ones are linked, and only within a project.
        let after = part(tx, job, "설치")?;
        assert!(tx.attempt(|tx| link(tx, whole, after, 0)).is_err());
        let (other, _) = setup_other(tx)?;
        assert!(tx.attempt(|tx| link(tx, other, after, 0)).is_err());
        // Without a length it has no day, and what waits for it starts as if it weren't there.
        link(tx, below[2], after, 0)?;
        plan(tx, after, 1)?;
        assert_eq!(dates(tx, after)?, "12-24 12-24");
        Ok(())
    })?;
    close(db)
}

fn setup_other(tx: &mut Tx) -> Res<(i64, i64)> {
    let job = job(tx, "다른 일")?;
    Ok((part(tx, job, "작업")?, job))
}

#[test]
fn nothing_waits_for_itself() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let (_, own) = works(tx)?;
        for (before, after) in [(own[0], own[0]), (own[1], own[0]), (own[3], own[0])] {
            let words = refusal(tx.attempt(|tx| link(tx, before, after, 0)));
            assert!(words.contains("서로를 기다리게"), "{words}");
        }
        // Nor by a change of what is there.
        let first = tx.links(ELEMENT, own[1], "before_ids")?[0];
        assert!(
            tx.attempt(|tx| tx.set(LINK, first, "before_id", own[2]))
                .is_err()
        );
        assert!(tx.attempt(|tx| link(tx, own[0], own[1], 3)).is_err());
        assert!(tx.attempt(|tx| plan(tx, own[0], -1)).is_err());
        assert!(tx.attempt(|tx| plan(tx, own[0], 3_651)).is_err());
        // An overlap is no circle.
        tx.set(LINK, first, "lag", -3)?;
        assert_eq!(dates(tx, own[1])?, "12-27 12-31");
        Ok(())
    })?;
    close(db)
}
