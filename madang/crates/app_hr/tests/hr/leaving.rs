use crate::setup::{Office, is_denied, refusal};
use app_hr::employee;
use mbase::{Date, Res};
use mkernel::*;

#[test]
fn leaving_ends_the_account_and_keeps_the_person() -> Res<()> {
    let office = Office::new()?;
    office.system(|tx| tx.set("res.users", office.ann, "password", "a hash"))?;
    let kim = office.with_account("김모의", office.ann)?;
    let told = office.leave_today(office.boss, kim)?;
    assert_eq!(told, "김모의 님을 퇴사로 바꾸고 계정을 막았습니다.");
    assert!(!office.is_active(office.ann)?);
    // An open session ends at its next request.
    assert!(office.as_user(office.ann, |_| Ok(())).is_err());
    office.system(|tx| {
        assert_eq!(tx.text("res.users", office.ann, "password")?, "");
        assert_eq!(tx.link(employee::MODEL, kim, "user_id")?, Some(office.ann));
        assert_eq!(tx.date(employee::MODEL, kim, "left_on")?, Some(tx.today()));
        Ok(())
    })?;
    let again = office.leave_today(office.boss, kim);
    assert!(refusal(again).contains("지금 상태에서"));
    Ok(())
}

#[test]
fn a_day_to_come_is_refused() -> Res<()> {
    let office = Office::new()?;
    let kim = office.with_account("김모의", office.ann)?;
    let later = vals! { "date" => Date::parse("2026-12-31")? };
    let refused = refusal(office.act(office.boss, kim, "leave", later));
    assert!(refused.starts_with("'퇴사일'은 오늘까지"), "{refused}");
    let none = refusal(office.act(office.boss, kim, "leave", vals! {}));
    assert_eq!(none, "'퇴사일'을 적어 주십시오.");
    assert!(office.is_active(office.ann)?);
    Ok(())
}

#[test]
fn who_comes_back_gets_the_account_from_an_administrator() -> Res<()> {
    let office = Office::new()?;
    let kim = office.with_account("김모의", office.ann)?;
    let old = Date::parse("2020-01-02")?;
    office.as_user(office.hr, |tx| {
        tx.set(employee::MODEL, kim, "hired_on", old)
    })?;
    office.leave_today(office.boss, kim)?;
    // The form of somebody who left has no such button, and the action refuses too.
    let password = || vals! { "password" => "new hash" };
    let early = office.act(office.admin, kim, "open_account", password());
    assert!(refusal(early).contains("지금 상태에서"));
    let told = office.act(office.boss, kim, "come_back", vals! {})?;
    assert!(told.contains("시스템 관리자가 다시 엽니다"), "{told}");
    office.system(|tx| {
        assert_eq!(tx.date(employee::MODEL, kim, "hired_on")?, Some(old));
        assert_eq!(tx.date(employee::MODEL, kim, "left_on")?, None);
        Ok(())
    })?;
    assert!(!office.is_active(office.ann)?);
    assert!(is_denied(office.act(
        office.boss,
        kim,
        "open_account",
        password()
    )));
    office.act(office.admin, kim, "open_account", password())?;
    assert!(office.is_active(office.ann)?);
    Ok(())
}

#[test]
fn who_is_hired_again_gets_a_new_first_day() -> Res<()> {
    let office = Office::new()?;
    let kim = office.person("김모의")?;
    let left = Date::parse("2026-12-01")?;
    office.act(office.boss, kim, "leave", vals! { "date" => left })?;
    let again = Date::parse("2026-12-24")?;
    office.act(office.boss, kim, "come_back", vals! { "hired_on" => again })?;
    office.system(|tx| {
        assert_eq!(tx.date(employee::MODEL, kim, "hired_on")?, Some(again));
        Ok(())
    })
}

#[test]
fn an_account_with_another_job_stays_open() -> Res<()> {
    let office = Office::new()?;
    let other = office.second_company()?;
    office.system(|tx| {
        tx.set(
            "res.users",
            office.ann,
            "company_ids",
            vec![Cmd::Link(other)],
        )
    })?;
    let here = office.with_account("김모의", office.ann)?;
    let there = office.system(|tx| {
        let vals = vals! { "name" => "김모의", "company_id" => other, "user_id" => office.ann };
        tx.create(employee::MODEL, vals)
    })?;
    let first = office.system(|tx| tx.link("res.users", office.ann, "company_id"))?;
    assert_ne!(first, Some(other));
    let told = office.leave_today(office.boss, here)?;
    assert!(told.contains("계정에서 이 회사를 뺐습니다"), "{told}");
    assert!(office.is_active(office.ann)?);
    // The next request already sees nothing of the company that was left.
    office.as_user(office.ann, |tx| {
        assert_eq!(tx.companies(), &[other]);
        assert_eq!(tx.search(employee::MODEL, Domain::All)?, vec![there]);
        Ok(())
    })?;
    office.system(|tx| {
        assert_eq!(tx.link("res.users", office.ann, "company_id")?, Some(other));
        Ok(())
    })?;
    let told = office.act(office.boss, here, "come_back", vals! {})?;
    assert!(told.contains("이 회사를 다시 더합니다"), "{told}");
    office.as_user(office.ann, |tx| {
        assert_eq!(tx.companies(), &[other]);
        Ok(())
    })?;
    office.leave_today(office.boss, here)?;
    office.system(|tx| {
        let today = vals! { "date" => tx.today() };
        tx.run_action(employee::MODEL, "leave", &[there], &today)
    })?;
    assert!(!office.is_active(office.ann)?);
    // Opened for the first job, the account no longer reaches the second.
    office.act(office.boss, here, "come_back", vals! {})?;
    let password = vals! { "password" => "new hash" };
    office.act(office.admin, here, "open_account", password)?;
    office.as_user(office.ann, |tx| {
        assert_eq!(
            Some(tx.companies()),
            first.as_ref().map(std::slice::from_ref)
        );
        Ok(())
    })
}

/// Else the manager of HR could take a company away from those who give out the rights.
#[test]
fn an_administrator_with_another_job_keeps_the_companies() -> Res<()> {
    let office = Office::new()?;
    let other = office.second_company()?;
    let root = office.with_account("관리인", office.admin)?;
    office.system(|tx| {
        let more = vec![Cmd::Link(other)];
        tx.set("res.users", office.admin, "company_ids", more)?;
        let vals = vals! { "name" => "관리인", "company_id" => other, "user_id" => office.admin };
        tx.create(employee::MODEL, vals)
    })?;
    let refused = refusal(office.leave_today(office.boss, root));
    assert!(refused.starts_with("시스템 관리자입니다"), "{refused}");
    office.system(|tx| {
        assert_eq!(tx.links("res.users", office.admin, "company_ids")?.len(), 2);
        Ok(())
    })
}

/// Else the manager of HR could take the program away from those who give out the rights.
#[test]
fn an_administrator_is_let_go_once_the_rights_are_gone() -> Res<()> {
    let office = Office::new()?;
    let root = office.with_account("관리인", office.admin)?;
    let refused = refusal(office.leave_today(office.boss, root));
    assert!(refused.starts_with("시스템 관리자입니다"), "{refused}");
    assert!(office.is_active(office.admin)?);
    office.system(|tx| {
        assert_eq!(tx.text(employee::MODEL, root, "state")?, "working");
        // Rights as an administrator don't help in the office.
        app_base::user::add_groups(tx, office.boss, &["base.system"])
    })?;
    assert!(office.leave_today(office.boss, root).is_err());
    let first = office.system(|tx| tx.xid("base.admin"))?;
    office.as_user(first, |tx| {
        let system = tx.xid("group/base.system")?;
        tx.set(
            "res.users",
            office.admin,
            "group_ids",
            vec![Cmd::Unlink(system)],
        )
    })?;
    office.leave_today(office.boss, root)?;
    assert!(!office.is_active(office.admin)?);
    Ok(())
}

#[test]
fn nobody_lets_themselves_go() -> Res<()> {
    let office = Office::new()?;
    let own = office.with_account("인사장", office.boss)?;
    let refused = refusal(office.leave_today(office.boss, own));
    assert!(refused.starts_with("자기 자신은"), "{refused}");
    assert!(office.is_active(office.boss)?);
    Ok(())
}
