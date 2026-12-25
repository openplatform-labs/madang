//! Open, won, lost, and back.

use crate::hands::{OUT, answer, record, run, say, submit, text};
use crate::setup::{Office, refusal};
use app_crm::lead::{self, MODEL};
use mbase::{Dec, Res};
use mkernel::*;

#[test]
fn a_won_chance_is_certain_and_has_nothing_left_to_do() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 500_000)?;
    office.as_user(office.ann, |tx| {
        let today = tx.today();
        tx.write(
            MODEL,
            &[id],
            vals! { "next_action" => "전화", "next_date" => today },
        )?;
        assert!(!tx.flag(MODEL, id, "commercial_id.is_customer")?);
        lead::win(tx, &[id])?;
        assert_eq!(tx.text(MODEL, id, "state")?, "won");
        assert_eq!(tx.int(MODEL, id, "probability")?, 100);
        assert_eq!(tx.dec(MODEL, id, "weighted")?, Dec::from_int(500_000)?);
        assert_eq!(tx.date(MODEL, id, "closed_on")?, Some(today));
        assert_eq!(tx.text(MODEL, id, "next_action")?, "");
        assert_eq!(tx.date(MODEL, id, "next_date")?, None);
        assert_eq!(tx.text(MODEL, id, "next_text")?, "");
        assert_eq!(tx.text(MODEL, id, "column_id.name")?, "수주");
        // Where it was won stays known.
        assert_eq!(tx.text(MODEL, id, "stage_id.name")?, "접수");
        assert!(tx.flag(MODEL, id, "commercial_id.is_customer")?);
        Ok(())
    })
}

#[test]
fn an_inquiry_can_be_lost_but_not_won() -> Res<()> {
    let office = Office::new()?;
    let id = office
        .system(|tx| tx.create(MODEL, vals! { "name" => "문의", "user_id" => office.ann }))?;
    let reason = office.reason()?;
    let refused = refusal(office.as_user(office.ann, |tx| lead::win(tx, &[id])));
    assert!(refused.contains("거래처가 없습니다"), "{refused}");
    office.as_user(office.ann, |tx| {
        assert!(!offered(tx, id)?.contains(&"win".to_string()));
        lead::lose(tx, &[id], reason, "")
    })
}

fn offered(tx: &mut Tx, id: i64) -> Res<Vec<String>> {
    let actions = tx.actions(MODEL, id)?;
    Ok(actions.iter().map(|action| action.name.clone()).collect())
}

#[test]
fn losing_takes_a_reason_and_coming_back_clears_it() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 500_000)?;
    let proposal = office.stage("제안")?;
    office.as_user(office.ann, |tx| {
        tx.set(MODEL, id, "stage_id", proposal)?;
        tx.set(MODEL, id, "probability", 65)
    })?;
    let mut browser = office.browser(office.ann)?;
    browser.visit(&format!("form/crm.lead/{id}"))?;
    run(&mut browser, "lose")?;
    submit(&mut browser, "lose")?;
    assert_eq!(
        text(&browser, "dialog", "/errors/reason"),
        "'실주 사유'을(를) 입력하십시오."
    );
    answer(&mut browser, "reason", record(office.reason()?));
    say(&mut browser, "note", "내년에 다시 묻기로 함.");
    submit(&mut browser, "lose")?;
    assert!(!browser.has("dialog"));
    assert_eq!(text(&browser, "main", "/badge/text"), "실주");
    assert!(browser.notice().contains("가격이 맞지 않음"));
    assert_eq!(
        text(&browser, "main", "/log/1/text"),
        "내년에 다시 묻기로 함."
    );
    office.as_user(office.ann, |tx| {
        assert_eq!(tx.int(MODEL, id, "probability")?, 0);
        assert!(tx.dec(MODEL, id, "weighted")?.is_zero());
        Ok(())
    })?;
    run(&mut browser, "reopen")?;
    assert_eq!(text(&browser, "main", "/badge/text"), "제안");
    browser.save(OUT, "states_lost")?;
    office.as_user(office.ann, |tx| {
        assert_eq!(tx.text(MODEL, id, "state")?, "open");
        assert_eq!(tx.link(MODEL, id, "lost_reason_id")?, None);
        assert_eq!(tx.date(MODEL, id, "closed_on")?, None);
        // What the person had estimated is over.
        assert_eq!(tx.int(MODEL, id, "probability")?, 50);
        Ok(())
    })
}

#[test]
fn no_step_can_be_taken_twice() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 500_000)?;
    let reason = office.reason()?;
    let not_now = "문서의 현재 상태에서는 할 수 없는 작업입니다.";
    office.as_user(office.ann, |tx| {
        assert_eq!(refusal(tx.attempt(|tx| lead::reopen(tx, &[id]))), not_now);
        lead::win(tx, &[id])?;
        assert_eq!(refusal(tx.attempt(|tx| lead::win(tx, &[id]))), not_now);
        let lost = tx.attempt(|tx| lead::lose(tx, &[id], reason, ""));
        assert_eq!(refusal(lost), not_now);
        lead::reopen(tx, &[id])?;
        lead::lose(tx, &[id], reason, "")?;
        assert_eq!(refusal(tx.attempt(|tx| lead::win(tx, &[id]))), not_now);
        Ok(())
    })
}

/// The probability is that of the stage until somebody knows better, and again in the next stage.
#[test]
fn the_probability_follows_the_stage() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 333_333)?;
    let (talk, proposal) = (office.stage("상담")?, office.stage("제안")?);
    office.as_user(office.ann, |tx| {
        assert_eq!(tx.int(MODEL, id, "probability")?, 10);
        // 33,333.3 won
        assert_eq!(tx.dec(MODEL, id, "weighted")?, Dec::from_int(33_333)?);
        tx.set(MODEL, id, "stage_id", talk)?;
        assert_eq!(tx.int(MODEL, id, "probability")?, 30);
        tx.set(MODEL, id, "probability", 45)?;
        tx.set(MODEL, id, "expected_revenue", 1000)?;
        assert_eq!(tx.int(MODEL, id, "probability")?, 45);
        assert_eq!(tx.dec(MODEL, id, "weighted")?, Dec::from_int(450)?);
        tx.set(MODEL, id, "stage_id", proposal)?;
        assert_eq!(tx.int(MODEL, id, "probability")?, 50);
        Ok(())
    })?;
    // A new estimate for the stage is for the chances that come into it from now on.
    office.system(|tx| tx.set("crm.stage", proposal, "probability", 60))?;
    office.as_user(office.ann, |tx| {
        assert_eq!(tx.int(MODEL, id, "probability")?, 50);
        Ok(())
    })
}

#[test]
fn numbers_that_make_no_sense_are_refused_at_their_field() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1000)?;
    let set = |field: &'static str, value: i64| {
        refusal(office.as_user(office.ann, |tx| tx.set(MODEL, id, field, value)))
    };
    let range = "'성공 확률(%)'은 0부터 100까지입니다.";
    assert_eq!(set("probability", 101), range);
    assert_eq!(set("probability", -1), range);
    assert_eq!(set("expected_revenue", -1), "'예상 매출'은 0 이상입니다.");
    office.as_user(office.ann, |tx| {
        tx.set(MODEL, id, "probability", 0)?;
        tx.set(MODEL, id, "probability", 100)?;
        assert_eq!(tx.text(MODEL, id, "state")?, "open");
        Ok(())
    })
}

/// The figures of the past would change with it.
#[test]
fn a_closed_chance_keeps_its_figures() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1000)?;
    office.as_user(office.ann, |tx| lead::win(tx, &[id]))?;
    let refused = refusal(office.as_user(office.ann, |tx| tx.set(MODEL, id, "probability", 50)));
    assert_eq!(refused, "수주한 기회의 성공 확률은 100입니다.");
    let refused = office.as_user(office.ann, |tx| {
        tx.set(MODEL, id, "partner_id", Value::Null)
    });
    assert_eq!(refusal(refused), "'거래처'가 있어야 수주할 수 있습니다.");
    let mut browser = office.browser(office.ann)?;
    browser.visit(&format!("form/crm.lead/{id}"))?;
    assert!(browser.component("main", "edit").is_none());
    Ok(())
}
