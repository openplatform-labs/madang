use crate::setup::{Office, is_denied};
use app_hr::{department, employee};
use mbase::{Date, Res};
use mkernel::*;

#[test]
fn everybody_finds_a_colleague_but_not_the_file() -> Res<()> {
    let office = Office::new()?;
    let (kim, gone) = (office.person("김모의")?, office.person("박떠남")?);
    office.leave_today(office.boss, gone)?;
    office.as_user(office.ann, |tx| {
        assert_eq!(tx.search(employee::MODEL, Domain::All)?, [kim]);
        assert!(tx.may_see(employee::MODEL, "phone")?);
        for hidden in ["code", "grade", "hired_on", "left_on", "user_id"] {
            assert!(!tx.may_see(employee::MODEL, hidden)?, "{hidden}");
            assert!(tx.get(employee::MODEL, kim, hidden).is_err(), "{hidden}");
            let asked = tx.search(employee::MODEL, field(hidden).is_set());
            assert!(asked.is_err(), "{hidden}");
        }
        Ok(())
    })?;
    assert!(is_denied(office.as_user(office.ann, |tx| {
        tx.set(employee::MODEL, kim, "phone", "1")
    })));
    assert!(is_denied(office.as_user(office.ann, |tx| {
        tx.text(employee::MODEL, gone, "name")
    })));
    Ok(())
}

#[test]
fn hr_corrects_and_the_manager_decides() -> Res<()> {
    let office = Office::new()?;
    let kim = office.person("김모의")?;
    office.as_user(office.hr, |tx| {
        let vals = vals! { "grade" => "대리", "hired_on" => Date::parse("2026-01-02")? };
        tx.write(employee::MODEL, &[kim], vals)
    })?;
    assert!(is_denied(office.as_user(office.hr, |tx| {
        tx.create(employee::MODEL, vals! { "name" => "새 사람" })
    })));
    assert!(is_denied(office.as_user(office.hr, |tx| {
        tx.create(department::MODEL, vals! { "name" => "새 부서" })
    })));
    assert!(is_denied(office.leave_today(office.hr, kim)));
    assert!(is_denied(office.leave_today(office.ann, kim)));
    assert!(is_denied(office.leave_today(office.admin, kim)));
    office.leave_today(office.boss, kim)?;
    Ok(())
}

#[test]
fn only_a_mistake_is_deleted() -> Res<()> {
    let office = Office::new()?;
    let mistake = office.person("오타")?;
    let linked = office.with_account("김모의", office.ann)?;
    let gone = office.person("박떠남")?;
    office.leave_today(office.boss, gone)?;
    let delete = |id: i64| office.as_user(office.boss, move |tx| tx.delete(employee::MODEL, &[id]));
    delete(mistake)?;
    assert!(is_denied(delete(linked)));
    assert!(is_denied(delete(gone)));
    Ok(())
}

/// An administrator needs the employee for the account, and no more.
#[test]
fn the_administrator_sees_the_account_and_not_the_file() -> Res<()> {
    let office = Office::new()?;
    office.with_account("김모의", office.ann)?;
    office.as_user(office.admin, |tx| {
        assert!(tx.may_see(employee::MODEL, "user_id")?);
        assert!(!tx.may_see(employee::MODEL, "grade")?);
        assert!(!tx.may(employee::MODEL, Access::Update)?);
        Ok(())
    })
}

#[test]
fn the_first_administrator_looks_after_the_people() -> Res<()> {
    let office = Office::new()?;
    office.system(|tx| {
        let admin = tx.xid("base.admin")?;
        assert!(app_base::user::members(tx, app_hr::MANAGER)?.contains(&admin));
        Ok(())
    })
}
