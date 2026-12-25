//! Moving cards.

use crate::hands::{OUT, answer, column, drop_card, record, submit, text};
use crate::setup::Office;
use app_crm::lead::{self, MODEL};
use mbase::Res;
use mkernel::*;

#[test]
fn a_card_goes_on_to_the_next_stage() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1_000_000)?;
    office.chance(office.ann, "책상", 2_000_000)?;
    let (first, talk) = (office.stage("접수")?, office.stage("상담")?);
    let mut browser = office.browser(office.ann)?;
    browser.visit("list/crm.lead")?;
    assert_eq!(text(&browser, "main", "/board/0/total"), "₩3,000,000");
    drop_card(&mut browser, id, first, talk)?;
    assert_eq!(browser.notice(), "");
    assert_eq!(column(&browser, "접수"), ["책상"]);
    assert_eq!(column(&browser, "상담"), ["의자"]);
    assert_eq!(text(&browser, "main", "/board/0/total"), "₩2,000,000");
    assert_eq!(text(&browser, "main", "/board/1/total"), "₩1,000,000");
    office.as_user(office.ann, |tx| {
        assert_eq!(tx.int(MODEL, id, "probability")?, 30);
        Ok(())
    })?;
    browser.save(OUT, "board_move")
}

#[test]
fn a_card_on_the_won_column_is_won() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1_000_000)?;
    let first = office.stage("접수")?;
    let won = office.stage("수주")?;
    let mut browser = office.browser(office.ann)?;
    browser.visit("list/crm.lead")?;
    drop_card(&mut browser, id, first, won)?;
    // It leaves the board, which shows what is open, so there have to be words.
    assert_eq!(browser.notice(), "'의자' 수주로 마쳤습니다.");
    assert_eq!(column(&browser, "접수"), Vec::<String>::new());
    browser.visit("list/crm.lead?facets=state:open,state:won")?;
    assert_eq!(column(&browser, "수주"), ["의자"]);
    browser.visit(&format!("form/crm.lead/{id}"))?;
    let badge = |at: &str| text(&browser, "main", &format!("/badge/{at}"));
    assert_eq!([badge("text"), badge("tone")], ["수주", "good"]);
    browser.visit("list/crm.lead?facets=state:open,state:won")?;
    // Dragged back by somebody who was too quick.
    drop_card(&mut browser, id, won, first)?;
    assert_eq!(column(&browser, "접수"), ["의자"]);
    office.as_user(office.ann, |tx| {
        assert_eq!(tx.text(MODEL, id, "state")?, "open");
        assert_eq!(tx.int(MODEL, id, "probability")?, 10);
        Ok(())
    })
}

#[test]
fn a_card_on_the_lost_column_asks_for_the_reason() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1_000_000)?;
    let first = office.stage("접수")?;
    let lost = office.stage("실주")?;
    let mut browser = office.browser(office.ann)?;
    browser.visit("list/crm.lead")?;
    drop_card(&mut browser, id, first, lost)?;
    assert!(browser.has("dialog"));
    // Until there is a reason the card stands where it was.
    assert_eq!(column(&browser, "접수"), ["의자"]);
    browser.press("dialog", "cancel", "action", &[])?;
    assert_eq!(column(&browser, "접수"), ["의자"]);
    drop_card(&mut browser, id, first, lost)?;
    answer(&mut browser, "reason", record(office.reason()?));
    submit(&mut browser, "lose")?;
    assert!(!browser.has("dialog"));
    assert_eq!(column(&browser, "접수"), Vec::<String>::new());
    assert!(browser.notice().contains("실주로 닫았습니다"));
    browser.save(OUT, "board_lost")?;
    office.as_user(office.ann, |tx| {
        assert_eq!(tx.text(MODEL, id, "state")?, "lost");
        Ok(())
    })
}

#[test]
fn a_won_card_is_not_lost_in_one_move() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1_000_000)?;
    office.as_user(office.ann, |tx| lead::win(tx, &[id]))?;
    let (won, lost) = (office.stage("수주")?, office.stage("실주")?);
    let mut browser = office.browser(office.ann)?;
    browser.visit("list/crm.lead?facets=")?;
    drop_card(&mut browser, id, won, lost)?;
    assert!(!browser.has("dialog"));
    assert_eq!(browser.notice(), "이미 끝난 기회입니다. 먼저 되살리십시오.");
    assert_eq!(column(&browser, "수주"), ["의자"]);
    Ok(())
}

/// Late ones first, those without a date last.
#[test]
fn the_most_urgent_card_stands_on_top() -> Res<()> {
    let office = Office::new()?;
    for (name, days) in [
        ("나중", Some(9)),
        ("없음", None),
        ("늦음", Some(-3)),
        ("오늘", Some(0)),
    ] {
        let id = office.chance(office.ann, name, 1000)?;
        office.system(|tx| {
            if let Some(days) = days {
                let date = tx.today().add_days(days)?;
                let vals = vals! { "next_action" => "전화", "next_date" => date };
                tx.write(MODEL, &[id], vals)?;
            }
            Ok(())
        })?;
    }
    let mut browser = office.browser(office.ann)?;
    browser.visit("list/crm.lead")?;
    assert_eq!(column(&browser, "접수"), ["늦음", "오늘", "나중", "없음"]);
    let looks = ["3일 지남", "오늘", "9일 남음", "다음 행동 없음"];
    for (place, look) in looks.iter().enumerate() {
        let path = format!("/board/0/cards/{place}/badges/0/text");
        assert_eq!(text(&browser, "main", &path), *look);
    }
    Ok(())
}

/// The same steps stand above the form.
#[test]
fn the_steps_above_the_form_move_it_too() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1000)?;
    let deal = office.stage("협상")?;
    let mut browser = office.browser(office.ann)?;
    browser.visit(&format!("form/crm.lead/{id}"))?;
    let stages = browser.data("main", "/stages");
    let labels: Vec<&str> = stages
        .as_arr()
        .unwrap()
        .iter()
        .map(|stage| stage.str("label").unwrap())
        .collect();
    assert_eq!(labels, ["접수", "상담", "제안", "협상"]);
    let deal = deal.to_string();
    browser.press("main", "track", "onSelect", &[("value", deal.as_str())])?;
    assert_eq!(text(&browser, "main", "/badge/text"), "협상");
    Ok(())
}
