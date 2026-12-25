//! What each group may do.

use crate::hands::{OUT, answer, cells, record, run, say, submit, text};
use crate::setup::{Office, partner};
use app_crm::lead::MODEL;
use mbase::{Error, Json, Res};
use mkernel::*;
use mui::testing::{Browser, user};

fn is_denied<T: std::fmt::Debug>(result: Res<T>) -> bool {
    matches!(result, Err(Error::Access(_)))
}

fn rail(browser: &Browser) -> String {
    browser.data("shell", "/rail").to_string()
}

#[test]
fn a_person_of_sales_own_works_on_theirs_and_on_nobodys() -> Res<()> {
    let office = Office::new()?;
    let mine = office.chance(office.ann, "내 것", 1)?;
    let bens = office.chance(office.ben, "남의 것", 1)?;
    let free = office.system(|tx| {
        let id = tx.create(MODEL, vals! { "name" => "빈 것" })?;
        tx.set(MODEL, id, "user_id", Value::Null)?;
        Ok(id)
    })?;
    office.as_user(office.ann, |tx| {
        let mut seen = tx.search(MODEL, Domain::All)?;
        seen.sort();
        assert_eq!(seen, [mine, free]);
        tx.set(MODEL, mine, "note", "x")?;
        assert!(!tx.may_record(MODEL, mine, Access::Delete)?);
        tx.run_action(MODEL, "take", &[free], &Vals::new())?;
        assert_eq!(tx.link(MODEL, free, "user_id")?, Some(office.ann));
        Ok(())
    })?;
    // Now it is hers, and Ben doesn't see it any more.
    office.as_user(office.ben, |tx| {
        assert_eq!(tx.search(MODEL, Domain::All)?, [bens]);
        Ok(())
    })?;
    assert!(is_denied(
        office.as_user(office.ann, |tx| tx.delete(MODEL, &[mine]))
    ));
    Ok(())
}

#[test]
fn sales_all_works_on_every_chance_but_deletes_none() -> Res<()> {
    let office = Office::new()?;
    let mine = office.chance(office.ann, "내 것", 1)?;
    let bens = office.chance(office.ben, "남의 것", 1)?;
    office.as_user(office.all, |tx| {
        assert_eq!(tx.count(MODEL, Domain::All)?, 2);
        tx.set(MODEL, bens, "note", "x")?;
        tx.set(MODEL, mine, "user_id", office.ben)
    })?;
    assert!(is_denied(
        office.as_user(office.all, |tx| tx.delete(MODEL, &[mine]))
    ));
    office.as_user(office.boss, |tx| tx.delete(MODEL, &[mine, bens]))
}

#[test]
fn only_the_manager_sets_things_up() -> Res<()> {
    let office = Office::new()?;
    for setting in ["crm.stage", "crm.team", "crm.lost_reason"] {
        for user in [office.ann, office.all] {
            let made = office.as_user(user, |tx| tx.create(setting, vals! { "name" => "새것" }));
            assert!(is_denied(made), "{setting}");
            let mut browser = office.browser(user)?;
            browser.visit(&format!("list/{setting}"))?;
            assert!(browser.component("main", "table").is_none(), "{setting}");
        }
        office.as_user(office.boss, |tx| {
            tx.create(setting, vals! { "name" => "새것" })
        })?;
        let mut boss = office.browser(office.boss)?;
        boss.visit(&format!("list/{setting}"))?;
        assert!(
            cells(&boss, "name").contains(&"새것".to_string()),
            "{setting}"
        );
        boss.save(OUT, &format!("rights_{setting}"))?;
    }
    assert!(!rail(&office.browser(office.ann)?).contains("crm.stage"));
    assert!(rail(&office.browser(office.boss)?).contains("crm.stage"));
    Ok(())
}

#[test]
fn who_does_not_sell_sees_nothing_of_it() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1)?;
    let clerk = user(&office.app, "clerk", &[app_base::USER])?;
    let mut browser = office.browser(clerk)?;
    assert!(!rail(&browser).contains("crm."));
    assert!(!browser.data("main", "").to_string().contains("crm."));
    for place in [
        "list/crm.lead".to_string(),
        "list/crm.step".to_string(),
        "list/crm.inquiry".to_string(),
        format!("form/crm.lead/{id}"),
        "report/crm.forecast".to_string(),
        "report/crm.results".to_string(),
        "report/crm.reasons".to_string(),
    ] {
        browser.visit(&place)?;
        assert_eq!(
            text(&browser, "main", "/notice"),
            mui::shell::errors::GONE,
            "{place}"
        );
    }
    assert!(!browser.session().contains("의자"));
    assert!(is_denied(
        office.as_user(clerk, |tx| tx.search(MODEL, Domain::All))
    ));
    Ok(())
}

/// Somebody of sales.own may give a chance away, but not write one into the name of another by hand.
#[test]
fn a_chance_is_handed_over_with_words() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1)?;
    let by_hand = office.as_user(office.ann, |tx| tx.set(MODEL, id, "user_id", office.ben));
    assert!(is_denied(by_hand));
    let mut browser = office.browser(office.ann)?;
    browser.visit(&format!("form/crm.lead/{id}"))?;
    run(&mut browser, "assign")?;
    submit(&mut browser, "assign")?;
    assert_eq!(
        text(&browser, "dialog", "/errors/user"),
        "'새 담당자'을(를) 입력하십시오."
    );
    answer(&mut browser, "user", record(office.ben));
    say(&mut browser, "note", "휴가 동안 부탁합니다.");
    submit(&mut browser, "assign")?;
    assert!(!browser.has("dialog"));
    browser.save(OUT, "rights_assign")?;
    office.as_user(office.ben, |tx| {
        assert_eq!(tx.link(MODEL, id, "user_id")?, Some(office.ben));
        let entry = tx.history(MODEL, id)?;
        let note = entry.iter().find(|entry| entry.kind == "note").unwrap();
        assert_eq!(
            (note.user.as_str(), note.body.as_str()),
            ("ann", "휴가 동안 부탁합니다.")
        );
        Ok(())
    })
}

#[test]
fn only_who_sells_can_look_after_a_chance() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1)?;
    let clerk = user(&office.app, "clerk", &[app_base::USER])?;
    let given = office.as_user(office.ann, |tx| {
        tx.run_action(MODEL, "assign", &[id], &vals! { "user" => clerk })
    });
    assert!(matches!(given, Err(Error::Invalid(_))), "{given:?}");
    let mut browser = office.browser(office.ann)?;
    browser.visit(&format!("form/crm.lead/{id}"))?;
    run(&mut browser, "assign")?;
    let args = vec![
        ("source", Json::from("dialog:crm.assign/user")),
        ("row", Json::from("")),
        ("query", Json::from("")),
        ("limit", Json::from(20)),
    ];
    let people = crate::hands::found(&mut browser, "recordSearch", args)?;
    assert!(people.contains(&"ben".to_string()), "{people:?}");
    assert!(!people.contains(&"clerk".to_string()), "{people:?}");
    Ok(())
}

/// The chances of a company are for those who work there, whatever their group.
#[test]
fn companies_stay_apart() -> Res<()> {
    let office = Office::new()?;
    let id = office.system(|tx| {
        let currency = tx.find("res.currency", Domain::All)?;
        let vals = vals! { "name" => "다른 회사", "currency_id" => currency };
        let company = tx.create("res.company", vals)?;
        let known = partner(tx, "거래처")?;
        let vals = vals! {
            "name" => "남의 회사 것", "partner_id" => known, "company_id" => company,
            "user_id" => Value::Null,
        };
        tx.create(MODEL, vals)
    })?;
    for user in [office.ann, office.all, office.boss] {
        office.as_user(user, |tx| {
            assert_eq!(tx.count(MODEL, Domain::All)?, 0);
            assert!(!tx.may_record(MODEL, id, Access::Read)?);
            Ok(())
        })?;
    }
    let given = office.system(|tx| tx.set(MODEL, id, "user_id", office.ann));
    assert!(matches!(given, Err(Error::Invalid(_))), "{given:?}");
    Ok(())
}
