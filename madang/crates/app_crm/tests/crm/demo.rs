use crate::hands::{OUT, text};
use crate::setup::demo;
use app_crm::lead;
use mbase::Res;
use mkernel::*;
use mui::testing::Browser;

#[test]
fn the_demo_reads_like_eight_weeks_of_work() -> Res<()> {
    let app = demo()?;
    app.run(&Ctx::system(), |tx| {
        let today = tx.today();
        let since = today.add_days(-56)?;
        for id in tx.search(lead::MODEL, Domain::All)? {
            let came = tx.date(lead::MODEL, id, "date")?.unwrap();
            let moved = tx.date(lead::MODEL, id, "active_on")?.unwrap();
            let staged = tx.date(lead::MODEL, id, "stage_since")?.unwrap();
            assert!(since <= came && came <= staged && came <= moved && moved <= today);
            if let Some(end) = tx.date(lead::MODEL, id, "closed_on")? {
                assert!(came <= end && end <= today);
            }
        }
        let of = |state: &str| field("state").eq(state);
        assert_eq!(tx.count(lead::MODEL, of("won"))?, 6);
        assert_eq!(tx.count(lead::MODEL, of("lost"))?, 6);
        assert_eq!(tx.count(lead::MODEL, of("open"))?, 18);
        Ok(())
    })
}

#[test]
fn loading_the_demo_twice_changes_nothing() -> Res<()> {
    let app = demo()?;
    let before = app.run(&Ctx::system(), |tx| tx.count(lead::MODEL, Domain::All))?;
    app.run(&Ctx::system(), app_crm::demo::load)?;
    let after = app.run(&Ctx::system(), |tx| tx.count(lead::MODEL, Domain::All))?;
    assert_eq!(before, after);
    Ok(())
}

#[test]
fn everybody_in_the_demo_gets_their_screens() -> Res<()> {
    let app = demo()?;
    for login in ["sales", "sales2", "manager"] {
        let user = app.run(&Ctx::system(), |tx| app_base::demo::user(tx, login))?;
        let mut browser = Browser::of(&app, user)?;
        for place in [
            "list/crm.lead",
            "list/crm.lead?view=table",
            "list/crm.lead?group=user_id&view=table",
            "list/crm.lead?view=chart",
            "list/crm.lead?facets=",
            "list/crm.step",
            "list/crm.inquiry",
            "report/crm.forecast",
            "report/crm.forecast?by=user_id",
            "report/crm.results",
            "report/crm.results?by=commercial_id",
            "report/crm.reasons",
        ] {
            browser.visit(place)?;
            assert_eq!(browser.location(), place, "{}", browser.notice());
        }
        let mut leads = Vec::new();
        for id in app.run(&Ctx::user(user), |tx| tx.search(lead::MODEL, Domain::All))? {
            browser.visit(&format!("form/crm.lead/{id}"))?;
            leads.push(text(&browser, "main", "/title"));
            browser.visit(&format!("form/crm.lead/{id}"))?;
        }
        assert!(leads.iter().all(|title| !title.is_empty()));
        browser.save(OUT, &format!("demo_{login}"))?;
    }
    Ok(())
}
