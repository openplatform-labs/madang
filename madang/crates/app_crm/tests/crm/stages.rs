//! The stages that a manager sets up, and the board that comes from them.

use crate::hands::columns;
use crate::setup::{Office, refusal};
use app_crm::lead::{self, MODEL};
use app_crm::stage;
use mbase::{Error, Res};
use mkernel::*;

#[test]
fn a_new_stage_is_a_new_column() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1)?;
    let demo = office.as_user(office.boss, |tx| {
        let vals = vals! { "name" => "시연", "sequence" => 25, "probability" => 40 };
        tx.create(stage::MODEL, vals)
    })?;
    let mut browser = office.browser(office.ann)?;
    browser.visit("list/crm.lead")?;
    let names: Vec<String> = columns(&browser)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(
        names,
        ["접수", "상담", "시연", "제안", "협상", "수주", "실주"]
    );
    office.as_user(office.ann, |tx| {
        tx.set(MODEL, id, "stage_id", demo)?;
        assert_eq!(tx.int(MODEL, id, "probability")?, 40);
        Ok(())
    })
}

#[test]
fn the_columns_for_won_and_lost_stay_as_they_are() -> Res<()> {
    let office = Office::new()?;
    office.as_user(office.boss, |tx| {
        for id in [stage::won(tx)?, stage::lost(tx)?] {
            let renamed = tx.attempt(|tx| tx.set(stage::MODEL, id, "name", "끝"));
            assert!(matches!(renamed, Err(Error::Access(_))), "{renamed:?}");
            let deleted = tx.attempt(|tx| tx.delete(stage::MODEL, &[id]));
            assert!(matches!(deleted, Err(Error::Access(_))), "{deleted:?}");
        }
        // A stage can't stand behind them, or it would be behind the end.
        let behind = tx.attempt(|tx| {
            tx.create(
                stage::MODEL,
                vals! { "name" => "끝의 끝", "sequence" => 10_000 },
            )
        });
        assert_eq!(refusal(behind), "'순서'는 0부터 9999까지입니다.");
        let sure = tx.attempt(|tx| {
            tx.create(
                stage::MODEL,
                vals! { "name" => "확실", "probability" => 101 },
            )
        });
        assert_eq!(refusal(sure), "'성공 확률(%)'은 0부터 100까지입니다.");
        Ok(())
    })
}

#[test]
fn a_stage_in_use_is_neither_put_away_nor_deleted() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1)?;
    let (first, talk) = (office.stage("접수")?, office.stage("상담")?);
    let put_away = || {
        office.as_user(office.boss, |tx| {
            tx.set(stage::MODEL, first, "active", false)
        })
    };
    assert_eq!(
        refusal(put_away()),
        "'접수' 단계에 진행 중인 기회가 있습니다. 다른 단계로 옮긴 뒤에 보관하십시오."
    );
    assert!(
        office
            .as_user(office.boss, |tx| tx.delete(stage::MODEL, &[first]))
            .is_err()
    );
    // What is closed doesn't keep a stage, but it comes back to one that is still there.
    office.as_user(office.ann, |tx| lead::win(tx, &[id]))?;
    put_away()?;
    office.as_user(office.ann, |tx| {
        lead::reopen(tx, &[id])?;
        assert_eq!(tx.link(MODEL, id, "stage_id")?, Some(talk));
        Ok(())
    })
}

#[test]
fn one_stage_for_all_teams_always_stays() -> Res<()> {
    let office = Office::new()?;
    let none_left = "모든 팀이 쓰는 단계가 적어도 하나 있어야 합니다.";
    let all = office.as_user(office.boss, |tx| {
        tx.search(stage::MODEL, field("result").eq("open"))
    })?;
    let deleted = office.as_user(office.boss, |tx| tx.delete(stage::MODEL, &all));
    assert_eq!(refusal(deleted), none_left);
    let put_away = office.as_user(office.boss, |tx| {
        tx.write(stage::MODEL, &all, vals! { "active" => false })
    });
    assert_eq!(refusal(put_away), none_left);
    let given_away = office.as_user(office.boss, |tx| {
        let team = tx.find("crm.team", Domain::All)?.unwrap();
        tx.write(stage::MODEL, &all, vals! { "team_ids" => vec![team] })
    });
    assert_eq!(refusal(given_away), none_left);
    office.as_user(office.boss, |tx| tx.delete(stage::MODEL, &all[1..]))
}

/// There is one stage for what was won and one for what was lost, so there is no second one to be had.
#[test]
fn a_stage_of_the_end_has_no_copy() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.browser(office.boss)?;
    let mut has_copy = |result: &str| -> Res<bool> {
        let id = office.system(|tx| tx.find(stage::MODEL, field("result").eq(result)))?;
        browser.visit(&format!("form/{}/{}", stage::MODEL, id.unwrap()))?;
        Ok(browser.component("main", "run_copy").is_some())
    };
    assert!(has_copy("open")?);
    assert!(!has_copy("won")?);
    assert!(!has_copy("lost")?);
    Ok(())
}
