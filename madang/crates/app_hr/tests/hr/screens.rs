use crate::hands::{OUT, cells, run, say, submit, text};
use crate::setup::Office;
use app_hr::{department, employee};
use mbase::{Json, Res};
use mkernel::*;

#[test]
fn the_list_starts_with_those_who_work_here() -> Res<()> {
    let office = Office::new()?;
    office.person("김모의")?;
    let gone = office.person("박떠남")?;
    office.leave_today(office.boss, gone)?;
    let mut browser = office.browser(office.boss)?;
    browser.visit("list/hr.employee")?;
    assert_eq!(cells(&browser, "name"), ["김모의"]);
    browser.save(OUT, "hr_list")?;
    browser.visit("list/hr.employee?facets=state:left")?;
    assert_eq!(cells(&browser, "name"), ["박떠남"]);
    Ok(())
}

#[test]
fn a_new_employee_is_written_and_let_go() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.browser(office.boss)?;
    browser.visit("list/hr.employee")?;
    browser.press("main", "new", "action", &[])?;
    browser.put("main", "/draft/name", Json::from("김모의"));
    browser.put("main", "/draft/code", Json::from("M1"));
    browser.press("main", "save", "action", &[])?;
    assert_eq!(text(&browser, "main", "/title"), "김모의");
    browser.save(OUT, "hr_form")?;
    run(&mut browser, "leave")?;
    assert_eq!(text(&browser, "dialog", "/answers/date"), "2026-12-24");
    browser.save(OUT, "hr_leave")?;
    submit(&mut browser, "leave")?;
    assert_eq!(browser.notice(), "김모의 님을 퇴사로 바꾸었습니다.");
    run(&mut browser, "come_back")?;
    submit(&mut browser, "come_back")?;
    assert_eq!(browser.notice(), "김모의 님을 재직으로 바꾸었습니다.");
    Ok(())
}

/// The whole way, with a password that the program turns into a hash: the new colleague logs in.
#[test]
fn the_administrator_gives_an_account_on_the_form() -> Res<()> {
    let office = Office::new()?;
    let kim = office.person("김모의")?;
    let mut browser = office.browser(office.admin)?;
    browser.visit(&format!("form/hr.employee/{kim}"))?;
    assert!(browser.component("main", "run_leave").is_none());
    run(&mut browser, "give_account")?;
    say(&mut browser, "login", "kim");
    say(&mut browser, "password", "a long enough one");
    browser.save(OUT, "hr_account")?;
    submit(&mut browser, "give_account")?;
    assert!(browser.notice().starts_with("'kim' 계정을 만들었습니다."));
    office.system(|tx| {
        let account = tx.link(employee::MODEL, kim, "user_id")?.unwrap_or(0);
        let hash = tx.text("res.users", account, "password")?;
        assert!(!hash.is_empty() && !hash.contains("a long enough one"));
        Ok(())
    })
}

/// The administration knows whose account it is, and nothing of the job. The office keeps the people, and gives no accounts.
#[test]
fn each_channel_has_its_own_form_of_an_employee() -> Res<()> {
    let office = Office::new()?;
    let kim = office.with_account("김모의", office.ann)?;
    office.as_user(office.boss, |tx| {
        let vals = vals! { "code" => "SECRET-1", "phone" => "02-0000-1234", "title" => "SECRET-2" };
        tx.write(employee::MODEL, &[kim], vals)
    })?;
    let mut root = office.browser(office.admin)?;
    for place in [
        "list/hr.employee".to_string(),
        format!("form/hr.employee/{kim}"),
    ] {
        root.visit(&place)?;
        let seen = root.data("main", "").to_string();
        assert!(seen.contains("김모의") && seen.contains("ann"), "{seen}");
        assert!(
            !seen.contains("SECRET") && !seen.contains("02-0000-1234"),
            "{seen}"
        );
    }
    assert!(root.component("main", "run_unlink_account").is_some());
    assert!(root.component("main", "edit").is_none());
    root.save(OUT, "hr_admin_form")?;
    let mut boss = office.browser(office.boss)?;
    boss.visit(&format!("form/hr.employee/{kim}"))?;
    assert!(boss.component("main", "run_unlink_account").is_none());
    assert!(boss.component("main", "edit").is_some());
    Ok(())
}

#[test]
fn who_left_still_leads_until_somebody_sees_it() -> Res<()> {
    let office = Office::new()?;
    let (kim, lee) = (office.person("김모의")?, office.person("이모의")?);
    let sales = office.department("영업부", None)?;
    office.as_user(office.boss, |tx| {
        tx.set(employee::MODEL, kim, "manager_id", lee)?;
        tx.set(department::MODEL, sales, "manager_id", lee)
    })?;
    let home = |user: i64| -> Res<String> {
        let mut browser = office.browser(user)?;
        browser.visit("home")?;
        Ok(browser.data("main", "").to_string())
    };
    assert!(!home(office.hr)?.contains("hr.lost"));
    office.leave_today(office.boss, lee)?;
    let seen = home(office.hr)?;
    assert!(seen.contains("hr.lost_boss"), "{seen}");
    assert!(seen.contains("hr.lost_head"), "{seen}");
    assert!(!home(office.ann)?.contains("hr.lost"));
    let mut browser = office.browser(office.hr)?;
    browser.visit("list/hr.employee?facets=lost_boss")?;
    assert_eq!(cells(&browser, "name"), ["김모의"]);
    browser.visit("list/hr.department?facets=lost_head")?;
    assert_eq!(cells(&browser, "full_name"), ["영업부"]);
    browser.visit(&format!("form/hr.employee/{kim}"))?;
    browser.save(OUT, "hr_lost_boss")
}

/// What a colleague may not see isn't on the screen either.
#[test]
fn a_colleague_gets_the_short_form() -> Res<()> {
    let office = Office::new()?;
    let kim = office.with_account("김모의", office.ann)?;
    office.as_user(office.hr, |tx| {
        let vals = vals! { "code" => "SECRET-1", "grade" => "SECRET-2", "phone" => "02-0000-1234" };
        tx.write(employee::MODEL, &[kim], vals)
    })?;
    office.as_user(office.hr, |tx| {
        tx.post(employee::MODEL, kim, "SECRET-3")?;
        Ok(())
    })?;
    let mut browser = office.browser(office.ann)?;
    for place in [
        "list/hr.employee".to_string(),
        format!("form/hr.employee/{kim}"),
    ] {
        browser.visit(&place)?;
        let seen = browser.data("main", "").to_string();
        assert!(seen.contains("02-0000-1234"), "{seen}");
        assert!(!seen.contains("SECRET"), "{seen}");
        assert!(!seen.contains("계정 없음"), "{seen}");
    }
    assert!(browser.component("main", "timeline").is_none());
    browser.save(OUT, "hr_colleague")?;
    let mut hr = office.browser(office.hr)?;
    hr.visit(&format!("form/hr.employee/{kim}"))?;
    assert!(hr.data("main", "/log").to_string().contains("SECRET-3"));
    Ok(())
}

/// It is shown once. Afterwards nobody can read it, on no screen and by no field.
#[test]
fn a_token_is_seen_once() -> Res<()> {
    let office = Office::new()?;
    let directory = crate::ad::connect(&office)?;
    let place = format!("form/hr.directory/{directory}");
    let mut root = office.browser(office.admin)?;
    root.visit(&place)?;
    assert!(root.component("main", "run_new_token").is_none());
    root.press("main", "help", "action", &[])?;
    submit(&mut root, "keep_token")?;
    root.visit(&place)?;
    assert!(root.component("main", "help").is_none());
    run(&mut root, "renew_token")?;
    let token = text(&root, "dialog", "/answers/token");
    let start = format!("madang_{directory}_");
    assert!(token.starts_with(&start) && token.len() > 64, "{token}");
    root.save(OUT, "hr_token")?;
    submit(&mut root, "keep_token")?;
    root.visit(&place)?;
    let secret = token.trim_start_matches(&start).to_string();
    let seen = root.data("main", "").to_string();
    assert!(!seen.contains(&secret), "{seen}");
    assert!(root.component("main", "run_keep_token").is_none());
    office.system(|tx| {
        let hash = tx.text("hr.directory", directory, "token_hash")?;
        assert!(!hash.is_empty() && hash != secret);
        Ok(())
    })?;
    let read = office.as_user(office.admin, |tx| {
        tx.text("hr.directory", directory, "token_hash")
    });
    assert!(crate::setup::is_denied(read));
    Ok(())
}
