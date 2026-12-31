//! Several chances become one.

use crate::hands::{OUT, answer, record, run, run_rows, submit, text};
use crate::setup::{Office, partner, refusal};
use app_crm::lead::{self, MODEL};
use mbase::{Dec, Json, Res};
use mkernel::*;
use mui::{Module, Screens};

fn merge(office: &Office, user: i64, stays: i64, others: Vec<i64>) -> Res<Outcome> {
    office.as_user(user, |tx| {
        let args = vals! { "stays" => stays, "others" => others.clone() };
        tx.run_action(MODEL, "merge", &[stays], &args)
    })
}

#[test]
fn what_one_lacks_comes_from_the_others() -> Res<()> {
    let office = Office::new()?;
    let (stays, second, third) = office.system(|tx| {
        let known = partner(tx, "모의상사")?;
        let red = tx.create("crm.tag", vals! { "name" => "빨강" })?;
        let blue = tx.create("crm.tag", vals! { "name" => "파랑" })?;
        let today = tx.today();
        let first = vals! {
            "name" => "첫째", "user_id" => office.ann, "phone" => "02-0000-0001",
            "tag_ids" => vec![red], "note" => "첫 메모",
        };
        let second = vals! {
            "name" => "둘째", "user_id" => office.ann, "phone" => "02-0000-0002",
            "expected_revenue" => 700, "tag_ids" => vec![red, blue], "is_important" => true,
        };
        let third = vals! {
            "name" => "셋째", "user_id" => office.ann, "partner_id" => known,
            "expected_revenue" => 900, "next_action" => "전화", "next_date" => today,
            "note" => "셋째 메모",
        };
        let first = tx.create(MODEL, first)?;
        let second = tx.create(MODEL, second)?;
        let third = tx.create(MODEL, third)?;
        tx.post(MODEL, second, "통화함")?;
        let what = "견본 보내기".to_string();
        let task = Task {
            user: office.ann,
            what,
            due: today,
        };
        tx.add_activity(MODEL, second, &task)?;
        Ok((first, second, third))
    })?;
    office.as_user(office.ann, |tx| {
        for id in [stays, second, third] {
            tx.follow_record(MODEL, id, true)?;
        }
        Ok(())
    })?;
    office.system(|tx| tx.post(MODEL, second, "다시 통화함"))?;
    merge(&office, office.ann, stays, vec![second, third])?;
    office.as_user(office.ann, |tx| {
        assert_eq!(tx.search(MODEL, Domain::All)?, [stays]);
        // Once, although all three were followed, and what was new about another is still new.
        assert_eq!(tx.followers(MODEL, stays)?.len(), 1);
        let news = tx.own_news()?;
        assert!(news.iter().all(|it| it.record == stays), "{news:?}");
        let note = Told::Note("다시 통화함".to_string());
        assert!(news.iter().any(|it| it.what == note), "{news:?}");
        assert_eq!(tx.text(MODEL, stays, "name")?, "첫째");
        assert_eq!(tx.text(MODEL, stays, "phone")?, "02-0000-0001");
        assert_eq!(tx.text(MODEL, stays, "partner_id.name")?, "모의상사");
        // The third is a chance already, so it comes before the second, which is an inquiry.
        assert_eq!(
            tx.dec(MODEL, stays, "expected_revenue")?,
            Dec::from_int(900)?
        );
        assert_eq!(tx.text(MODEL, stays, "next_action")?, "전화");
        assert_eq!(tx.links(MODEL, stays, "tag_ids")?.len(), 2);
        assert!(tx.flag(MODEL, stays, "is_important")?);
        assert_eq!(tx.text(MODEL, stays, "note")?, "첫 메모\n\n셋째 메모");
        // What somebody still has to do is about the one that stays.
        let todos = tx.own_activities()?;
        assert_eq!((todos.len(), todos[0].record), (1, stays));
        let history = tx.history(MODEL, stays)?;
        let notes: Vec<&str> = history
            .iter()
            .filter(|entry| entry.kind == "note")
            .map(|entry| entry.body.as_str())
            .collect();
        assert_eq!(
            notes,
            [
                "합친 기회: O2612-00003 셋째, O2612-00002 둘째",
                "다시 통화함",
                "통화함"
            ]
        );
        Ok(())
    })
}

#[test]
fn the_dialog_proposes_what_looks_the_same() -> Res<()> {
    let office = Office::new()?;
    let (one, same, _) = office.system(|tx| {
        let known = partner(tx, "모의상사")?;
        let vals = vals! { "name" => "상자", "partner_id" => known, "user_id" => office.ann };
        let one = tx.create(MODEL, vals.clone())?;
        let same = tx.create(MODEL, vals)?;
        let other = tx.create(
            MODEL,
            vals! { "name" => "다른 것", "user_id" => office.ann },
        )?;
        Ok((one, same, other))
    })?;
    let mut browser = office.browser(office.ann)?;
    browser.visit(&format!("form/crm.lead/{one}"))?;
    run(&mut browser, "merge")?;
    let id = |path: &str| text(&browser, "dialog", path);
    assert_eq!(id("/answers/stays/id"), one.to_string());
    assert_eq!(id("/answers/others/0/id"), same.to_string());
    assert_eq!(id("/answers/others/1/id"), "");
    submit(&mut browser, "merge")?;
    assert!(!browser.has("dialog"));
    assert_eq!(browser.location(), format!("form/crm.lead/{one}"));
    browser.save(OUT, "merge_form")
}

#[test]
fn the_selected_rows_are_merged_into_the_one_that_came_furthest() -> Res<()> {
    let office = Office::new()?;
    let early = office.chance(office.ann, "이른 것", 1)?;
    let late = office.chance(office.ann, "늦은 것", 2)?;
    let deal = office.stage("협상")?;
    office.system(|tx| tx.set(MODEL, late, "stage_id", deal))?;
    let mut browser = office.browser(office.ann)?;
    browser.visit("list/crm.lead?view=table")?;
    run_rows(&mut browser, "merge", &[early, late])?;
    assert_eq!(
        text(&browser, "dialog", "/answers/stays/id"),
        late.to_string()
    );
    submit(&mut browser, "merge")?;
    office.as_user(office.ann, |tx| {
        assert_eq!(tx.search(MODEL, Domain::All)?, [late]);
        Ok(())
    })
}

#[test]
fn some_things_can_not_be_merged() -> Res<()> {
    let office = Office::new()?;
    let mut ids = Vec::new();
    for name in ["가", "나", "다", "라", "마", "바"] {
        ids.push(office.chance(office.ann, name, 1)?);
    }
    let (stays, others) = (ids[0], ids[1..].to_vec());
    let refused = refusal(merge(&office, office.ann, stays, others.clone()));
    assert!(refused.contains("한 번에 5건까지"), "{refused}");
    let itself = refusal(merge(&office, office.ann, stays, vec![stays]));
    assert_eq!(itself, "'합칠 기회'를 하나 이상 고르십시오.");
    office.as_user(office.ann, |tx| lead::win(tx, &[others[0]]))?;
    let refused = refusal(merge(&office, office.ann, stays, vec![others[0]]));
    assert_eq!(refused, "'나'은(는) 이미 끝난 기회라 합칠 수 없습니다.");
    // Nothing has happened, and five are not too many.
    assert_eq!(office.system(|tx| tx.count(MODEL, Domain::All))?, 6);
    merge(&office, office.ann, stays, others[1..].to_vec())?;
    assert_eq!(office.system(|tx| tx.count(MODEL, Domain::All))?, 2);
    Ok(())
}

/// Who sells may merge what is theirs, also without the right to delete, but not swallow what is somebody else's.
#[test]
fn the_chances_of_others_can_not_be_swallowed() -> Res<()> {
    let office = Office::new()?;
    let mine = office.chance(office.ann, "내 것", 1)?;
    let secret = office.chance(office.ben, "남의 비밀", 1)?;
    let refused = refusal(merge(&office, office.ann, mine, vec![secret]));
    assert_eq!(refused, "고를 수 없는 기회가 있습니다.");
    let refused = refusal(merge(&office, office.ann, mine, vec![424_242]));
    assert_eq!(refused, "고를 수 없는 기회가 있습니다.");
    let mut browser = office.browser(office.ann)?;
    browser.visit(&format!("form/crm.lead/{mine}"))?;
    run(&mut browser, "merge")?;
    answer(&mut browser, "others", Json::Arr(vec![record(secret)]));
    submit(&mut browser, "merge")?;
    assert_eq!(
        text(&browser, "dialog", "/errors/others"),
        "고를 수 없는 항목입니다."
    );
    assert!(!browser.session().contains("비밀"));
    merge(&office, office.all, mine, vec![secret])?;
    Ok(())
}

const PAPERS: Module = Module {
    models: |b: &mut Builder| {
        b.model("test.paper", "서류")
            .field("lead_id", many2one("기회", MODEL))
            .permit(app_crm::OWN, "r", Domain::All)
            .done()?;
        b.extend(MODEL)
            .on_change(&["merged_into_id"], move_papers)
            .done()
    },
    screens: |_: &mut Screens| {},
    admin: mui::no_screens,
};

fn move_papers(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if let Some(stays) = tx.link(MODEL, *id, "merged_into_id")? {
            let papers = tx.search("test.paper", field("lead_id").eq(*id))?;
            tx.write("test.paper", &papers, vals! { "lead_id" => stays })?;
        }
    }
    Ok(())
}

/// As API.md tells the later modules.
#[test]
fn the_documents_of_other_modules_can_move_over() -> Res<()> {
    let office = Office::with(&[PAPERS])?;
    let stays = office.chance(office.ann, "남을 것", 1)?;
    let gone = office.chance(office.ann, "갈 것", 1)?;
    let paper = office.system(|tx| tx.create("test.paper", vals! { "lead_id" => gone }))?;
    merge(&office, office.ann, stays, vec![gone])?;
    office.system(|tx| {
        assert_eq!(tx.link("test.paper", paper, "lead_id")?, Some(stays));
        assert!(!tx.exists(MODEL, gone)?);
        Ok(())
    })
}
