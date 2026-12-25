use crate::hands::{OUT, columns, text};
use crate::setup::Office;
use mbase::Res;
use mkernel::*;

#[test]
fn a_new_installation_has_what_everybody_needs() -> Res<()> {
    let office = Office::new()?;
    office.system(|tx| {
        let stages = tx.search("crm.stage", field("result").eq("open"))?;
        assert_eq!(stages.len(), 4);
        assert_eq!(tx.count("crm.team", Domain::All)?, 1);
        assert_eq!(tx.count("crm.lost_reason", Domain::All)?, 6);
        assert_eq!(tx.count("crm.lead", Domain::All)?, 0);
        let admin = tx.xid("base.admin")?;
        assert!(app_base::user::members(tx, app_crm::MANAGER)?.contains(&admin));
        Ok(())
    })
}

#[test]
fn the_board_is_the_first_screen_of_the_stage() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "포장 상자", 1_000_000)?;
    office.system(|tx| {
        let vals = vals! {
            "next_action" => "견적 보내기",
            "next_date" => tx.today().add_days(-2)?,
            "is_important" => true,
        };
        tx.write("crm.lead", &[id], vals)
    })?;
    let mut browser = office.browser(office.ann)?;
    assert_eq!(text(&browser, "shell", "/rail/1/id"), "crm");
    let first = text(&browser, "shell", "/rail/1/location");
    browser.visit(&first)?;
    let names: Vec<String> = columns(&browser)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["접수", "상담", "제안", "협상", "수주", "실주"]);
    assert_eq!(text(&browser, "main", "/board/0/total"), "₩1,000,000");
    let card = |path: &str| text(&browser, "main", &format!("/board/0/cards/0/{path}"));
    assert_eq!(card("title"), "포장 상자");
    assert_eq!(card("sub"), "포장 상자 상회");
    assert_eq!(card("amount"), "₩1,000,000");
    assert_eq!(card("note"), "견적 보내기 · ann");
    assert_eq!(card("badges/0/text"), "2일 지남");
    assert_eq!(card("badges/0/tone"), "bad");
    assert_eq!(card("badges/1/text"), "중요");
    browser.save(OUT, "start_board")
}

/// The first chance is written on an empty form, and everything that can be known is there already.
#[test]
fn a_new_chance_takes_a_title_and_a_partner() -> Res<()> {
    let office = Office::new()?;
    let partner = office.system(|tx| crate::setup::partner(tx, "모의상사"))?;
    let mut browser = office.browser(office.ann)?;
    browser.visit("list/crm.lead")?;
    browser.press("main", "new", "action", &[])?;
    assert_eq!(text(&browser, "main", "/draft/user_id/label"), "ann");
    assert_eq!(text(&browser, "main", "/draft/date"), "2026-12-24");
    browser.put("main", "/draft/name", mbase::Json::from("의자 서른 개"));
    browser.press("main", "name", "onChange", &[])?;
    browser.put("main", "/draft/partner_id", crate::hands::record(partner));
    browser.press("main", "partner_id", "onChange", &[])?;
    browser.press("main", "save", "action", &[])?;
    assert_eq!(text(&browser, "main", "/notice"), "");
    assert_eq!(text(&browser, "main", "/title"), "의자 서른 개");
    assert_eq!(text(&browser, "main", "/kind"), "기회");
    office.as_user(office.ann, |tx| {
        let id = tx.find("crm.lead", Domain::All)?.unwrap();
        assert_eq!(tx.text("crm.lead", id, "code")?, "O2612-00001");
        assert_eq!(tx.text("crm.lead", id, "team_id.name")?, "영업팀");
        assert_eq!(tx.int("crm.lead", id, "probability")?, 10);
        Ok(())
    })?;
    browser.save(OUT, "start_new")
}
