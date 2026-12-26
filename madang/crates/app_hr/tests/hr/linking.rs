//! Who in the directory is who here is for an administrator to say.

use crate::ad::{Ad, USERS, approve, connect, link, man, on_run, told, waiting};
use crate::hands::{OUT, cells};
use crate::setup::{Office, is_denied, refusal};
use app_hr::directory::{self, End, ITEM, PERSON};
use app_hr::employee;
use mbase::Res;
use mkernel::*;

#[test]
fn an_account_with_the_same_login_is_only_proposed() -> Res<()> {
    let office = Office::new()?;
    let kim = office.with_account("김모의", office.ann)?;
    let directory = connect(&office)?;
    let mut ad = Ad::new();
    ad.add_user(man("ann", "김앤").with("title", "과장"));
    ad.send(&office, directory)?;
    let (_, reason) = told(&office, "김앤")?;
    assert!(
        reason.starts_with("로그인이 'ann' 계정과 같습니다"),
        "{reason}"
    );
    // Approving alone links nobody.
    approve(&office, office.admin)?;
    office.system(|tx| {
        assert_eq!(tx.text(employee::MODEL, kim, "name")?, "김모의");
        assert_eq!(tx.count(PERSON, Domain::All)?, 0);
        Ok(())
    })?;
    // The question stays, and isn't asked again every few minutes.
    assert_eq!(ad.send(&office, directory)?, End::Same);
    link(&office, "김앤")?;
    assert_eq!(ad.send(&office, directory)?, End::Applied);
    office.system(|tx| {
        assert_eq!(tx.text(employee::MODEL, kim, "name")?, "김앤");
        assert_eq!(tx.text(employee::MODEL, kim, "title")?, "과장");
        assert_eq!(tx.link(employee::MODEL, kim, "user_id")?, Some(office.ann));
        assert_eq!(tx.count(ITEM, field("is_open").eq(true))?, 0);
        Ok(())
    })
}

#[test]
fn an_account_without_an_employee_gets_one() -> Res<()> {
    let office = Office::new()?;
    let directory = connect(&office)?;
    let mut ad = Ad::new();
    ad.add_user(man("ann", "김앤"));
    ad.add_user(man("hr", "박인사"));
    ad.send(&office, directory)?;
    let run = waiting(&office)?;
    // All at once, on the plan that waits. It is made anew and waits on.
    office.as_user(office.admin, |tx| {
        let items = tx.search(ITEM, field("may_link").eq(true))?;
        assert_eq!(items.len(), 2);
        tx.run_action(ITEM, "link", &items, &vals! {})
    })?;
    assert_eq!(waiting(&office)?, run);
    approve(&office, office.admin)?;
    office.system(|tx| {
        let ann = tx.find(employee::MODEL, field("user_id").eq(office.ann))?;
        assert_eq!(tx.text(employee::MODEL, ann.unwrap(), "name")?, "김앤");
        assert_eq!(tx.count(PERSON, Domain::All)?, 2);
        // The rights are what they were.
        let hr = tx.links("res.users", office.hr, "group_ids")?;
        assert_eq!(hr, [tx.xid("group/hr.user")?]);
        Ok(())
    })
}

#[test]
fn who_was_hired_again_is_found_by_the_number() -> Res<()> {
    let office = Office::new()?;
    let directory = connect(&office)?;
    let mut ad = Ad::new();
    ad.add_user(man("kim", "김모의").with("code", "M1"));
    ad.add_user(man("lee", "이모의"));
    ad.settle(&office, directory)?;
    ad.man("id-kim").is_active = false;
    ad.send(&office, directory)?;
    // A new id with the old number and the old login. The old id is still there, and disabled.
    let mut again = man("kim", "김모의").with("code", "M1");
    again.fields.insert("title", "부장".to_string());
    ad.people.insert("id-new".to_string(), again);
    ad.join(USERS, "id-new");
    assert_eq!(ad.send(&office, directory)?, End::Applied);
    let (_, reason) = told(&office, "김모의")?;
    assert!(reason.contains("다시 입사한 사람이면"), "{reason}");
    link(&office, "김모의")?;
    assert_eq!(ad.send(&office, directory)?, End::Applied);
    office.system(|tx| {
        let kim = tx.search(employee::MODEL, field("name").eq("김모의"))?;
        assert_eq!(kim.len(), 1);
        assert_eq!(tx.text(employee::MODEL, kim[0], "state")?, "working");
        assert_eq!(tx.text(employee::MODEL, kim[0], "title")?, "부장");
        assert!(tx.flag(employee::MODEL, kim[0], "user_id.active")?);
        Ok(())
    })?;
    assert_eq!(ad.send(&office, directory)?, End::Same);
    Ok(())
}

/// It is for emergencies, so nothing in the directory may close it.
#[test]
fn the_first_administrator_is_never_linked() -> Res<()> {
    let office = Office::new()?;
    let directory = connect(&office)?;
    let mut ad = Ad::new();
    ad.add_user(man("admin", "나쁜이"));
    ad.add_user(man("__system__", "더나쁜이"));
    ad.send(&office, directory)?;
    office.system(|tx| {
        assert_eq!(tx.count(ITEM, Domain::All)?, 2);
        assert_eq!(tx.count(ITEM, field("may_link").eq(true))?, 0);
        Ok(())
    })?;
    // An employee with it, linked by hand, may leave. The account stays.
    let first = office.system(|tx| tx.xid("base.admin"))?;
    ad.add(man("cho", "조모의"));
    ad.send(&office, directory)?;
    approve(&office, office.admin)?;
    let cho = office.system(|tx| tx.find(employee::MODEL, field("name").eq("조모의")))?;
    office.act(
        office.admin,
        cho.unwrap(),
        "link_account",
        vals! { "user" => first },
    )?;
    ad.man("id-cho").is_active = false;
    assert_eq!(ad.send(&office, directory)?, End::Applied);
    assert!(office.is_active(first)?);
    Ok(())
}

#[test]
fn cutting_and_removing_leave_everybody_as_they_are() -> Res<()> {
    let office = Office::new()?;
    let directory = connect(&office)?;
    let mut ad = Ad::new();
    ad.add_user(man("kim", "김모의"));
    ad.settle(&office, directory)?;
    office.as_user(office.admin, |tx| tx.delete(directory::MODEL, &[directory]))?;
    office.system(|tx| {
        let kim = tx
            .find(employee::MODEL, field("name").eq("김모의"))?
            .unwrap();
        assert!(!tx.flag(employee::MODEL, kim, "is_linked")?);
        assert!(tx.flag(employee::MODEL, kim, "user_id.active")?);
        assert_eq!(tx.count(PERSON, Domain::All)?, 0);
        assert_eq!(tx.count(directory::RUN, Domain::All)?, 0);
        tx.set(employee::MODEL, kim, "name", "김새로")
    })
}

#[test]
fn only_administrators_know_of_it() -> Res<()> {
    let office = Office::new()?;
    let directory = connect(&office)?;
    let mut ad = Ad::new();
    ad.add_user(man("ann", "김앤"));
    ad.send(&office, directory)?;
    for user in [office.ann, office.hr, office.boss] {
        for model in [
            directory::MODEL,
            directory::RUN,
            ITEM,
            PERSON,
            directory::RIGHT,
        ] {
            let seen = office.as_user(user, |tx| tx.search(model, Domain::All));
            assert!(is_denied(seen), "{model}");
        }
        let mut browser = office.browser(user)?;
        browser.visit("home")?;
        assert!(!browser.data("main", "").to_string().contains("hr.sync"));
    }
    // What was sent is for nobody.
    let raw = office.as_user(office.admin, |tx| tx.search("hr.sync.part", Domain::All));
    assert!(is_denied(raw));
    Ok(())
}

#[test]
fn an_administrator_decides_on_the_screens() -> Res<()> {
    let office = Office::new()?;
    let directory = connect(&office)?;
    let mut ad = Ad::new();
    ad.add_user(man("ann", "김앤"));
    ad.add_user(man("kim", "김모의").with("department", "영업부"));
    ad.send(&office, directory)?;
    let mut browser = office.browser(office.admin)?;
    browser.visit("home")?;
    let home = browser.data("main", "").to_string();
    assert!(
        home.contains("hr.sync_waiting") && home.contains("hr.sync_held"),
        "{home}"
    );
    browser.visit("list/hr.directory")?;
    browser.save(OUT, "hr_directories")?;
    browser.visit(&format!("form/hr.directory/{directory}"))?;
    browser.save(OUT, "hr_directory")?;
    browser.visit("list/hr.sync.held")?;
    assert_eq!(cells(&browser, "name"), ["김앤"]);
    browser.save(OUT, "hr_held")?;
    let run = waiting(&office)?.unwrap();
    browser.visit(&format!("form/hr.sync.run/{run}"))?;
    assert!(browser.component("main", "run_approve").is_some());
    // Nobody is left out of what the administrator reads before approving.
    let all = on_run(&office, office.admin, "show_items")?;
    let Outcome::OpenList { model, domain, .. } = all else {
        panic!("no list");
    };
    assert_eq!(office.system(|tx| tx.count(&model, domain.clone()))?, 2);
    browser.visit("list/hr.sync.item")?;
    assert_eq!(cells(&browser, "name").len(), 2);
    browser.visit(&format!("form/hr.sync.run/{run}"))?;
    browser.save(OUT, "hr_run")?;
    let item = office.system(|tx| tx.find(ITEM, field("name").eq("김앤")))?;
    browser.visit(&format!("form/hr.sync.item/{}", item.unwrap()))?;
    assert!(browser.component("main", "run_link").is_some());
    browser.save(OUT, "hr_item")?;
    on_run(&office, office.admin, "approve")?;
    browser.visit("home")?;
    assert!(
        browser
            .data("main", "")
            .to_string()
            .contains("hr.no_password")
    );
    browser.visit("list/hr.employee?facets=no_password")?;
    assert_eq!(cells(&browser, "name"), ["김모의"]);
    let kim = office.system(|tx| tx.find(employee::MODEL, field("name").eq("김모의")))?;
    let mut boss = office.browser(office.boss)?;
    boss.visit(&format!("form/hr.employee/{}", kim.unwrap()))?;
    assert!(boss.component("main", "run_leave").is_none());
    boss.save(OUT, "hr_linked")
}

#[test]
fn limits_and_ids_are_checked() -> Res<()> {
    let office = Office::new()?;
    let directory = connect(&office)?;
    let set = |name: &str, value: Value| {
        office.as_user(office.admin, |tx| {
            tx.set(directory::MODEL, directory, name, value.clone())
        })
    };
    assert!(refusal(set("percent", Value::Int(101))).starts_with("'또는 전체의 몇 %'"));
    assert!(refusal(set("least", Value::Int(-1))).starts_with("'저절로 줄이는"));
    assert!(refusal(set("account_group", Value::from(" g"))).starts_with("'계정 그룹의 ID'"));
    Ok(())
}

#[test]
fn only_what_is_proposed_is_linked() -> Res<()> {
    let office = Office::new()?;
    let directory = connect(&office)?;
    let mut ad = Ad::new();
    ad.add_user(man("ann", "김앤"));
    ad.add_user(man("admin", "나쁜이"));
    ad.add_user(man("kim", "김모의"));
    ad.send(&office, directory)?;
    let every = office.system(|tx| tx.search(ITEM, Domain::All))?;
    assert_eq!(every.len(), 3);
    // The first administrator, who is held for good, alone and all at once.
    let bad = office.system(|tx| tx.search(ITEM, field("login").eq("admin")))?;
    assert_eq!(bad.len(), 1);
    for items in [&bad, &every] {
        let done = office.as_user(office.admin, |tx| {
            tx.run_action(ITEM, "link", items, &vals! {})
        });
        let refused = refusal(done);
        assert!(refused.contains("같은 사람으로 잇기"), "{refused}");
    }
    office.system(|tx| {
        assert_eq!(tx.count(PERSON, Domain::All)?, 0);
        assert_eq!(tx.count(employee::MODEL, Domain::All)?, 0);
        Ok(())
    })
}
