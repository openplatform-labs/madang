use crate::setup::{Office, is_denied, refusal};
use app_hr::employee;
use mbase::Res;
use mkernel::*;

#[test]
fn an_account_starts_with_the_least_rights() -> Res<()> {
    let office = Office::new()?;
    let kim = office.person("김모의")?;
    office.as_user(office.hr, |tx| {
        tx.set(employee::MODEL, kim, "email", "kim@mosang.example")
    })?;
    let args = || vals! { "login" => " kim ", "password" => "a hash" };
    for who in [office.ann, office.hr, office.boss] {
        assert!(is_denied(office.act(who, kim, "give_account", args())));
    }
    office.act(office.admin, kim, "give_account", args())?;
    office.system(|tx| {
        let account = tx.link(employee::MODEL, kim, "user_id")?.unwrap_or(0);
        assert_eq!(tx.text("res.users", account, "login")?, "kim");
        assert_eq!(tx.text("res.users", account, "name")?, "김모의");
        assert_eq!(
            tx.text("res.users", account, "email")?,
            "kim@mosang.example"
        );
        assert_eq!(tx.text("res.users", account, "password")?, "a hash");
        assert_eq!(
            tx.links("res.users", account, "group_ids")?,
            [tx.xid("group/base.user")?]
        );
        Ok(())
    })?;
    let twice = office.act(office.admin, kim, "give_account", args());
    assert!(refusal(twice).contains("지금 상태에서"));
    Ok(())
}

#[test]
fn a_taken_login_leaves_nothing_behind() -> Res<()> {
    let office = Office::new()?;
    let kim = office.person("김모의")?;
    let give = |login: &str, password: &str| {
        let args = vals! { "login" => login, "password" => password };
        refusal(office.act(office.admin, kim, "give_account", args))
    };
    assert!(!give("ann", "a hash").starts_with("not refused"));
    assert_eq!(give("", "a hash"), "'로그인'을 적어 주십시오.");
    assert_eq!(give("kim", ""), "'첫 비밀번호'를 적어 주십시오.");
    office.system(|tx| {
        assert_eq!(tx.link(employee::MODEL, kim, "user_id")?, None);
        Ok(())
    })
}

#[test]
fn an_account_belongs_to_one_employee() -> Res<()> {
    let office = Office::new()?;
    office.with_account("김모의", office.ann)?;
    let lee = office.person("이모의")?;
    let ann = || vals! { "user" => office.ann };
    let refused = refusal(office.act(office.admin, lee, "link_account", ann()));
    assert!(refused.starts_with("이 계정은 이미"), "{refused}");
    assert!(is_denied(office.act(
        office.boss,
        lee,
        "link_account",
        ann()
    )));
    Ok(())
}

/// The answer of a dialog comes from outside.
#[test]
fn only_an_open_account_of_the_company_is_linked() -> Res<()> {
    let office = Office::new()?;
    let kim = office.person("김모의")?;
    let (machine, stranger) = office.system(|tx| {
        let machine = field("login").eq(app_base::user::SYSTEM_LOGIN);
        let machine = Query::new(machine).archived();
        let machine = tx.page("res.users", &machine)?;
        Ok((machine.first().copied().unwrap_or(0), 999_999))
    })?;
    let link = |user: i64| {
        let args = vals! { "user" => user };
        refusal(office.act(office.admin, kim, "link_account", args))
    };
    for user in [machine, stranger] {
        assert_eq!(link(user), "'계정'은 사용 중인 것이어야 합니다.");
    }
    let other = office.second_company()?;
    office.system(|tx| {
        let vals = vals! { "company_id" => other, "company_ids" => vec![other] };
        tx.write("res.users", &[office.ann], vals)
    })?;
    assert!(link(office.ann).contains("이 사원의 회사에서 일하지 않습니다"));
    Ok(())
}

#[test]
fn an_unlinked_account_goes_its_own_way() -> Res<()> {
    let office = Office::new()?;
    let kim = office.with_account("김모의", office.ann)?;
    office.act(office.admin, kim, "unlink_account", vals! {})?;
    office.leave_today(office.boss, kim)?;
    assert!(office.is_active(office.ann)?);
    Ok(())
}
