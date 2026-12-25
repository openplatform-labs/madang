use crate::setup::{Office, refusal};
use app_hr::{department, employee};
use mbase::{Date, Error, Res};
use mkernel::*;

#[test]
fn numbers_are_unique_and_may_be_missing() -> Res<()> {
    let office = Office::new()?;
    let (kim, lee) = (office.person("김모의")?, office.person("이모의")?);
    let number = |id: i64, code: &str| {
        let code = code.to_string();
        office.as_user(office.hr, move |tx| {
            tx.set(employee::MODEL, id, "code", code.as_str())
        })
    };
    number(kim, "M1")?;
    assert!(refusal(number(lee, "M1")).starts_with("'사번'이 같은"));
    // The number of somebody who left isn't given again.
    office.leave_today(office.boss, kim)?;
    assert!(refusal(number(lee, "M1")).starts_with("'사번'이 같은"));
    number(lee, "M2")
}

#[test]
fn a_boss_is_somebody_else_who_works_here() -> Res<()> {
    let office = Office::new()?;
    let (kim, lee, gone) = (
        office.person("김모의")?,
        office.person("이모의")?,
        office.person("박떠남")?,
    );
    let boss = |id: i64, boss: i64| {
        office.as_user(office.hr, move |tx| {
            tx.set(employee::MODEL, id, "manager_id", boss)
        })
    };
    assert_eq!(refusal(boss(kim, kim)), "'상사'는 자기 자신일 수 없습니다.");
    // A circle of two happens in directories, and nothing here follows it.
    boss(kim, lee)?;
    boss(lee, kim)?;
    office.leave_today(office.boss, gone)?;
    let left = boss(kim, gone);
    assert!(matches!(left, Err(Error::Invalid(_))), "{left:?}");
    Ok(())
}

#[test]
fn nobody_starts_after_leaving() -> Res<()> {
    let office = Office::new()?;
    let kim = office.person("김모의")?;
    let hired = Date::parse("2026-12-20")?;
    office.as_user(office.hr, |tx| {
        tx.set(employee::MODEL, kim, "hired_on", hired)
    })?;
    let early = vals! { "date" => Date::parse("2026-12-19")? };
    let refused = refusal(office.act(office.boss, kim, "leave", early));
    assert_eq!(refused, "'입사일'은 퇴사일보다 뒤일 수 없습니다.");
    office.act(office.boss, kim, "leave", vals! { "date" => hired })?;
    Ok(())
}

/// The state and the last day come from the action, since the account hangs on it.
#[test]
fn no_form_changes_the_state_or_the_account() -> Res<()> {
    let office = Office::new()?;
    let kim = office.person("김모의")?;
    let forbidden = [
        vals! { "state" => "left" },
        vals! { "left_on" => Date::parse("2026-12-01")? },
        vals! { "user_id" => office.admin },
    ];
    let save = |edits: Vals| {
        office.as_user(office.boss, |tx| {
            let seen = tx.int(employee::MODEL, kim, "write_seq")?;
            tx.save(employee::MODEL, Some(kim), seen, edits.clone())
        })
    };
    for edits in forbidden {
        assert!(save(edits.clone()).is_err(), "{edits:?}");
    }
    save(vals! { "grade" => "대리" })?;
    office.system(|tx| {
        assert_eq!(tx.text(employee::MODEL, kim, "state")?, "working");
        assert_eq!(tx.link(employee::MODEL, kim, "user_id")?, None);
        Ok(())
    })
}

#[test]
fn a_leader_of_a_department_stays_in_the_company() -> Res<()> {
    let office = Office::new()?;
    let other = office.second_company()?;
    let kim = office.person("김모의")?;
    let sales = office.department("영업부", None)?;
    office.as_user(office.boss, |tx| {
        tx.set(department::MODEL, sales, "manager_id", kim)
    })?;
    let moved = office.system(|tx| tx.set(employee::MODEL, kim, "company_id", other));
    assert!(refusal(moved).contains("부서장"));
    Ok(())
}
