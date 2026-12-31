//! The screens, as each of the people gets them.

use crate::setup::*;
use app_account::entry;
use app_job::{MANAGER, OWNER, USER};
use mbase::Res;
use mkernel::*;
use mui::App;
use mui::testing::{Browser, open, user};

const FOLDER: &str = env!("CARGO_TARGET_TMPDIR");
const AMOUNT: &str = "7654321";

/// A project of `chief` with 7,654,321 spent and as much promised.
fn office() -> Res<(App, i64, i64, i64)> {
    let app = open(&MODULES)?;
    let chief = user(&app, "chief", &[OWNER])?;
    let member = user(&app, "member", &[USER, app_purchase::USER])?;
    let job = app.run(&Ctx::system(), |tx| {
        let vals = vals! {
            "name" => "설비 납품", "user_id" => chief, "member_ids" => vec![member],
        };
        let job = tx.create(JOB, vals)?;
        let own = part(tx, job, "제작")?;
        let shop = vendor(tx, "가온지업")?;
        let (work, steel) = (service(tx, "제작")?, product(tx, "강판", "0")?);
        let order = buy(
            tx,
            shop,
            own,
            &[(work, "2", "7654321"), (steel, "5", "100")],
        )?;
        receive(tx, order, &["5"])?;
        let bill = draft(tx, order, "1", TODAY)?;
        entry::post(tx, &[bill])?;
        Ok(job)
    })?;
    Ok((app, chief, member, job))
}

/// What stands on the page, with every number as it is without commas.
fn page(browser: &Browser) -> String {
    format!("{:?}", browser.data("main", "")).replace(',', "")
}

#[test]
fn the_chief_sees_what_it_costs() -> Res<()> {
    let (app, chief, _, job) = office()?;
    let mut chief = Browser::of(&app, chief)?;
    for route in ["list/job.job", "list/job.element", "list/job.cost"] {
        chief.visit(route)?;
        assert_eq!(
            chief.data("main", "/notice").as_str().unwrap_or(""),
            "",
            "{route}"
        );
        chief.save(FOLDER, &route.replace('/', "_"))?;
    }
    assert!(page(&chief).contains(AMOUNT), "{}", page(&chief));
    chief.visit(&format!("form/job.job/{job}"))?;
    chief.save(FOLDER, "form_job")?;
    assert!(page(&chief).contains(AMOUNT), "{}", page(&chief));
    let row = app.run(&Ctx::system(), |tx| {
        tx.find(COST, field("is_total").eq(true))
    })?;
    chief.visit(&format!("form/job.cost/{}", row.unwrap()))?;
    chief.save(FOLDER, "form_cost")?;
    assert!(page(&chief).contains(AMOUNT));
    chief.visit("home")?;
    Ok(())
}

/// The member may buy, but the numbers of the project are nowhere for them: not on its page, not in a list, not in the
/// search. The orders are, for these are their work.
#[test]
fn a_member_sees_no_amount() -> Res<()> {
    let (app, _, member, job) = office()?;
    let mut member = Browser::of(&app, member)?;
    for route in [
        format!("form/job.job/{job}"),
        "list/job.job".to_string(),
        "list/job.element".to_string(),
        "home".to_string(),
    ] {
        member.visit(&route)?;
        assert!(!page(&member).contains(AMOUNT), "{route}");
    }
    let row = app.run(&Ctx::system(), |tx| {
        tx.find(COST, field("is_total").eq(true))
    })?;
    for route in [
        "list/job.cost".to_string(),
        format!("form/job.cost/{}", row.unwrap()),
    ] {
        let _ = member.visit(&route);
        assert!(!page(&member).contains(AMOUNT), "{route}");
    }
    Ok(())
}

#[test]
fn the_setup_is_for_the_manager() -> Res<()> {
    let (app, ..) = office()?;
    let boss = user(&app, "boss", &[MANAGER])?;
    let mut boss = Browser::of(&app, boss)?;
    boss.visit("list/job.kind")?;
    assert!(page(&boss).contains("외주비"));
    boss.visit("list/job.cost")?;
    assert!(page(&boss).contains(AMOUNT));
    Ok(())
}
