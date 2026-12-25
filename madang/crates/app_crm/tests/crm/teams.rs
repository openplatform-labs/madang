//! Who belongs to which team, and which stages it has.

use crate::hands::{column, drop_card, text};
use crate::setup::{Office, refusal};
use app_crm::lead::MODEL;
use app_crm::{stage, team};
use mbase::{Error, Res};
use mkernel::*;

#[test]
fn a_chance_goes_to_the_team_of_who_looks_after_it() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1)?;
    let team_of = || office.system(|tx| tx.text(MODEL, id, "team_id.name"));
    // With one team there is nothing to choose.
    assert_eq!(team_of()?, "영업팀");
    let (export, shop) = office.as_user(office.boss, |tx| {
        let export = vals! { "name" => "수출팀", "member_ids" => vec![office.ben] };
        let shop = vals! { "name" => "매장팀", "user_id" => office.all };
        Ok((
            tx.create(team::MODEL, export)?,
            tx.create(team::MODEL, shop)?,
        ))
    })?;
    office.system(|tx| {
        assert_eq!(team::of(tx, Some(office.ben), None)?, Some(export));
        // Who leads a team is in it.
        assert_eq!(team::of(tx, Some(office.all), None)?, Some(shop));
        // Somebody in none of several.
        assert_eq!(team::of(tx, Some(office.ann), None)?, None);
        assert_eq!(team::of(tx, None, None)?, None);
        Ok(())
    })?;
    office.as_user(office.all, |tx| tx.set(MODEL, id, "user_id", office.ben))?;
    assert_eq!(team_of()?, "수출팀");
    Ok(())
}

#[test]
fn a_team_has_stages_of_its_own() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1)?;
    let (export, sample, all_teams) = office.as_user(office.boss, |tx| {
        let export = tx.create(
            team::MODEL,
            vals! { "name" => "수출팀", "member_ids" => vec![office.ben] },
        )?;
        let vals = vals! { "name" => "견본 발송", "sequence" => 5, "team_ids" => vec![export] };
        let sample = tx.create(stage::MODEL, vals)?;
        Ok((export, sample, stage::of_team(tx, None)?))
    })?;
    assert_eq!(all_teams.len(), 4);
    office.system(|tx| {
        assert_eq!(stage::first(tx, Some(export))?, sample);
        assert_eq!(stage::of_team(tx, Some(export))?.len(), 5);
        Ok(())
    })?;
    // Nobody can put it into a stage that its team doesn't have, also not on the board.
    let first = office.stage("접수")?;
    let mut browser = office.browser(office.all)?;
    browser.visit("list/crm.lead")?;
    drop_card(&mut browser, id, first, sample)?;
    assert_eq!(
        browser.notice(),
        "'단계'의 '견본 발송'은(는) 여기에서 고를 수 없습니다."
    );
    assert_eq!(column(&browser, "접수"), ["의자"]);
    office.as_user(office.all, |tx| tx.set(MODEL, id, "team_id", export))?;
    browser.visit("list/crm.lead")?;
    drop_card(&mut browser, id, first, sample)?;
    assert_eq!(column(&browser, "견본 발송"), ["의자"]);
    // Leaving the team, it leaves the stage.
    office.as_user(office.boss, |tx| {
        let first = tx.find(team::MODEL, field("name").eq("영업팀"))?;
        tx.write(MODEL, &[id], vals! { "team_id" => first })
    })?;
    office.as_user(office.all, |tx| {
        assert_eq!(tx.text(MODEL, id, "stage_id.name")?, "접수");
        Ok(())
    })
}

#[test]
fn a_team_of_a_company_has_people_of_that_company() -> Res<()> {
    let office = Office::new()?;
    let made = office.system(|tx| {
        let currency = tx.find("res.currency", Domain::All)?;
        let vals = vals! { "name" => "다른 회사", "currency_id" => currency };
        let company = tx.create("res.company", vals)?;
        let vals = vals! {
            "name" => "둘째 팀", "company_id" => company, "member_ids" => vec![office.ann],
        };
        tx.create(team::MODEL, vals)
    });
    let refused = refusal(made);
    assert!(
        refused.starts_with("ann 님은 이 팀의 회사에서"),
        "{refused}"
    );
    let twice = office.as_user(office.boss, |tx| {
        tx.create(team::MODEL, vals! { "name" => "영업팀" })
    });
    assert!(matches!(twice, Err(Error::Invalid(_))), "{twice:?}");
    Ok(())
}

/// In the form it happens while the user is still writing.
#[test]
fn the_form_shows_the_team_at_once() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1)?;
    office.as_user(office.boss, |tx| {
        tx.create(
            team::MODEL,
            vals! { "name" => "수출팀", "member_ids" => vec![office.ben] },
        )
    })?;
    let mut browser = office.browser(office.all)?;
    browser.visit(&format!("form/crm.lead/{id}"))?;
    browser.press("main", "edit", "action", &[])?;
    browser.put("main", "/draft/user_id", crate::hands::record(office.ben));
    browser.press("main", "user_id", "onChange", &[])?;
    assert_eq!(text(&browser, "main", "/draft/team_id/label"), "수출팀");
    Ok(())
}

/// The manager takes a stage away from a team that has chances in it.
#[test]
fn a_chance_in_a_stage_of_another_team_can_still_be_edited() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1)?;
    let talk = office.stage("상담")?;
    office.as_user(office.ann, |tx| tx.set(MODEL, id, "stage_id", talk))?;
    office.as_user(office.boss, |tx| {
        let export = tx.create(team::MODEL, vals! { "name" => "수출팀" })?;
        tx.set(stage::MODEL, talk, "team_ids", vec![export])
    })?;
    let mut browser = office.browser(office.ann)?;
    browser.visit(&format!("form/crm.lead/{id}"))?;
    browser.press("main", "edit", "action", &[])?;
    browser.put("main", "/draft/name", mbase::Json::from("의자 열 개"));
    browser.press("main", "save", "action", &[])?;
    assert_eq!(text(&browser, "main", "/title"), "의자 열 개");
    browser.visit("list/crm.lead")?;
    drop_card(&mut browser, id, talk, office.stage("제안")?)?;
    assert_eq!(column(&browser, "제안"), ["의자 열 개"]);
    Ok(())
}
