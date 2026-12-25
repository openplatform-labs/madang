//! The next action, on the home screen and on the form.

use crate::hands::{OUT, cells, run, run_queue, say, submit, text};
use crate::setup::{Office, refusal};
use app_crm::lead::{MODEL, STALLED_AFTER};
use mbase::Res;
use mkernel::*;

/// Gives a chance something to do in so many days.
fn plan(office: &Office, id: i64, action: &str, days: i32) -> Res<()> {
    office.system(|tx| {
        let date = tx.today().add_days(days)?;
        tx.write(
            MODEL,
            &[id],
            vals! { "next_action" => action, "next_date" => date },
        )
    })
}

#[test]
fn one_dialog_finishes_an_action_and_sets_the_following_one() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1_000_000)?;
    plan(&office, id, "견적 보내기", -1)?;
    let mut browser = office.browser(office.ann)?;
    let first = |path: &str| format!("/queues/crm.next/items/0/{path}");
    assert_eq!(text(&browser, "main", &first("title")), "의자");
    assert_eq!(text(&browser, "main", &first("sub")), "견적 보내기");
    assert_eq!(text(&browser, "main", &first("due/text")), "1일 지남");
    assert_eq!(
        text(&browser, "main", &first("action/label")),
        "행동 마치기"
    );
    run_queue(&mut browser, "crm.next", id, "finish_step")?;
    assert_eq!(text(&browser, "dialog", "/answers/done"), "견적 보내기");
    say(&mut browser, "memo", "금액이 조금 높다고 함.");
    say(&mut browser, "next_action", "단가 다시 보내기");
    say(&mut browser, "next_date", "2026-12-28");
    submit(&mut browser, "finish_step")?;
    assert!(!browser.has("dialog"));
    assert_eq!(
        browser.notice(),
        "'견적 보내기' 마쳤습니다. 다음은 단가 다시 보내기 (12월 28일)입니다."
    );
    // Nothing is left for today.
    let count = browser.data("main", "/queues/crm.next/count");
    assert_eq!(count.as_int(), Some(0));
    browser.save(OUT, "next_home")?;
    office.as_user(office.ann, |tx| {
        let history = tx.history(MODEL, id)?;
        let note = history.iter().find(|entry| entry.kind == "note").unwrap();
        assert_eq!(note.body, "완료: 견적 보내기\n금액이 조금 높다고 함.");
        assert_eq!(note.user, "ann");
        assert_eq!(
            tx.text(MODEL, id, "next_text")?,
            "단가 다시 보내기 (12월 28일)"
        );
        Ok(())
    })
}

#[test]
fn an_action_can_end_without_another_one() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1_000_000)?;
    plan(&office, id, "전화", 3)?;
    let mut browser = office.browser(office.ann)?;
    browser.visit(&format!("form/crm.lead/{id}"))?;
    run(&mut browser, "finish_step")?;
    submit(&mut browser, "finish_step")?;
    assert!(browser.notice().contains("다음 행동은 정하지 않았습니다"));
    // The form offers to plan one now.
    run(&mut browser, "plan_step")?;
    say(&mut browser, "next_action", "방문");
    say(&mut browser, "next_date", "2026-12-24");
    submit(&mut browser, "plan_step")?;
    assert_eq!(browser.notice(), "다음은 방문 (오늘)입니다.");
    Ok(())
}

#[test]
fn an_action_needs_a_day_and_a_day_an_action() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1_000_000)?;
    plan(&office, id, "전화", 0)?;
    let mut browser = office.browser(office.ann)?;
    browser.visit(&format!("form/crm.lead/{id}"))?;
    run(&mut browser, "finish_step")?;
    say(&mut browser, "next_action", "방문");
    submit(&mut browser, "finish_step")?;
    assert_eq!(
        text(&browser, "dialog", "/errors/next_date"),
        "'할 날'이 있어야 다음 행동을 잊지 않습니다."
    );
    say(&mut browser, "next_action", "");
    say(&mut browser, "next_date", "2026-12-30");
    submit(&mut browser, "finish_step")?;
    assert_eq!(
        text(&browser, "dialog", "/errors/next_action"),
        "'다음 행동'에 그날 할 일을 적으십시오."
    );
    say(&mut browser, "next_action", "방문");
    say(&mut browser, "next_date", "2026-12-23");
    submit(&mut browser, "finish_step")?;
    assert_eq!(
        text(&browser, "dialog", "/errors/next_date"),
        "'할 날'은 오늘이나 그 뒤로 고르십시오."
    );
    // The refused tries left nothing behind.
    office.as_user(office.ann, |tx| {
        assert_eq!(tx.text(MODEL, id, "next_action")?, "전화");
        let notes = tx.history(MODEL, id)?;
        assert!(notes.iter().all(|entry| entry.kind != "note"));
        Ok(())
    })
}

#[test]
fn an_inquiry_is_among_the_actions_of_the_day_too() -> Res<()> {
    let office = Office::new()?;
    let id = office
        .system(|tx| tx.create(MODEL, vals! { "name" => "문의", "user_id" => office.ann }))?;
    let mut browser = office.browser(office.ann)?;
    let count = |browser: &mui::testing::Browser, place: usize| {
        let path = format!("/rail/1/children/{place}/count");
        browser.data("shell", &path).as_int()
    };
    // Untouched, it counts as an inquiry; planned for today, as an action.
    assert_eq!((count(&browser, 1), count(&browser, 2)), (None, Some(1)));
    plan(&office, id, "전화", 0)?;
    browser.visit("home")?;
    assert_eq!((count(&browser, 1), count(&browser, 2)), (Some(1), None));
    plan(&office, id, "전화", 1)?;
    browser.visit("home")?;
    assert_eq!((count(&browser, 1), count(&browser, 2)), (None, None));
    browser.visit("list/crm.step")?;
    assert_eq!(cells(&browser, "name"), ["문의"]);
    Ok(())
}

#[test]
fn a_chance_without_plans_stalls_after_two_weeks() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1_000_000)?;
    let quiet_for = |days: i32| {
        office.system(|tx| {
            let since = tx.today().add_days(-days)?;
            tx.set(MODEL, id, "active_on", since)
        })?;
        let browser = office.browser(office.ann)?;
        let count = browser.data("main", "/queues/crm.stalled/count");
        Res::Ok(count.as_int().unwrap_or(0))
    };
    assert_eq!(quiet_for(STALLED_AFTER - 1)?, 0);
    assert_eq!(quiet_for(STALLED_AFTER)?, 1);
    let mut browser = office.browser(office.ann)?;
    run_queue(&mut browser, "crm.stalled", id, "plan_step")?;
    say(&mut browser, "next_action", "전화");
    say(&mut browser, "next_date", "2026-12-24");
    submit(&mut browser, "plan_step")?;
    let count = browser.data("main", "/queues/crm.stalled/count");
    assert_eq!(count.as_int(), Some(0));
    Ok(())
}

/// Two see the same inquiry. Who takes it plans what to do next.
#[test]
fn an_untouched_inquiry_waits_on_the_home_screen() -> Res<()> {
    let office = Office::new()?;
    let id = office.system(|tx| {
        let vals =
            vals! { "name" => "문의", "company_name" => "새 회사", "user_id" => Value::Null };
        tx.create(MODEL, vals)
    })?;
    let mut ann = office.browser(office.ann)?;
    let mut ben = office.browser(office.ben)?;
    let first = |browser: &mui::testing::Browser, path: &str| {
        text(browser, "main", &format!("/queues/crm.new/items/0/{path}"))
    };
    assert_eq!(first(&ann, "sub"), "새 회사");
    assert_eq!(first(&ben, "action/id"), "take");
    run_queue(&mut ann, "crm.new", id, "take")?;
    assert_eq!(first(&ann, "action/id"), "plan_step");
    ben.visit("home")?;
    assert_eq!(first(&ben, "title"), "");
    run_queue(&mut ann, "crm.new", id, "plan_step")?;
    // One row of many was pressed, so the question says which.
    let root = ann.component("dialog", "root").unwrap();
    assert_eq!(root.str("note")?, "문의");
    say(&mut ann, "next_action", "전화");
    say(&mut ann, "next_date", "2026-12-24");
    submit(&mut ann, "plan_step")?;
    assert_eq!(first(&ann, "title"), "");
    Ok(())
}

#[test]
fn who_sees_all_chances_sees_whose_stand_still() -> Res<()> {
    let office = Office::new()?;
    for (user, name) in [(office.ann, "의자"), (office.boss, "책상")] {
        let id = office.chance(user, name, 1)?;
        office.system(|tx| {
            let since = tx.today().add_days(-STALLED_AFTER)?;
            tx.set(MODEL, id, "active_on", since)
        })?;
    }
    let boss = office.browser(office.boss)?;
    let sub = |place: usize| {
        let path = format!("/queues/crm.stalled/items/{place}/sub");
        text(&boss, "main", &path)
    };
    assert_eq!([sub(0), sub(1)], ["의자 상회 · ann", "책상 상회"]);
    Ok(())
}

#[test]
fn whatever_somebody_does_counts_as_movement() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1_000_000)?;
    let talk = office.stage("상담")?;
    let forget = || {
        office.system(|tx| {
            let long_ago = tx.today().add_days(-40)?;
            let vals = vals! { "active_on" => long_ago, "stage_since" => long_ago };
            tx.write(MODEL, &[id], vals)
        })
    };
    let moved = || {
        office.system(|tx| {
            let today = Some(tx.today());
            let active = tx.date(MODEL, id, "active_on")? == today;
            Ok((active, tx.date(MODEL, id, "stage_since")? == today))
        })
    };
    forget()?;
    office.as_user(office.ann, |tx| tx.set(MODEL, id, "note", "아무 말"))?;
    assert_eq!(moved()?, (false, false));
    office.as_user(office.ann, |tx| tx.post(MODEL, id, "통화함"))?;
    assert_eq!(moved()?, (true, false));
    forget()?;
    office.as_user(office.ann, |tx| tx.set(MODEL, id, "stage_id", talk))?;
    assert_eq!(moved()?, (true, true));
    forget()?;
    office.as_user(office.ann, |tx| tx.set(MODEL, id, "expected_revenue", 5))?;
    assert_eq!(moved()?, (true, false));
    Ok(())
}

#[test]
fn the_kernel_refuses_half_a_plan_everywhere() -> Res<()> {
    let office = Office::new()?;
    let id = office.chance(office.ann, "의자", 1_000_000)?;
    let half = office.as_user(office.ann, |tx| tx.set(MODEL, id, "next_action", "전화"));
    assert_eq!(refusal(half), "'할 날'이 있어야 다음 행동을 잊지 않습니다.");
    let half = office.as_user(office.ann, |tx| {
        let today = tx.today();
        tx.set(MODEL, id, "next_date", today)
    });
    assert_eq!(refusal(half), "'다음 행동'에 그날 할 일을 적으십시오.");
    Ok(())
}

/// What has no date yet stands at the end, so that somebody plans it.
#[test]
fn the_list_of_actions_goes_by_date() -> Res<()> {
    let office = Office::new()?;
    office.chance(office.ann, "계획 없음", 1)?;
    for (name, days) in [("나중", 5), ("지남", -2), ("오늘", 0)] {
        let id = office.chance(office.ann, name, 1)?;
        plan(&office, id, "전화", days)?;
    }
    office.chance(office.ben, "남의 것", 1)?;
    let mut browser = office.browser(office.ann)?;
    browser.visit("list/crm.step")?;
    let names = cells(&browser, "name");
    assert_eq!(names, ["지남", "오늘", "나중", "계획 없음"]);
    browser.visit("list/crm.step?facets=todo")?;
    assert_eq!(cells(&browser, "name"), ["지남", "오늘"]);
    Ok(())
}

/// An inquiry that nobody has taken has no contact card and no plan, and its row says so.
#[test]
fn a_row_says_who_it_is_and_what_is_missing() -> Res<()> {
    let office = Office::new()?;
    office.system(|tx| {
        let vals =
            vals! { "name" => "문의", "company_name" => "새 회사", "user_id" => Value::Null };
        tx.create(MODEL, vals)
    })?;
    let planned = office.system(|tx| {
        let partner = crate::setup::partner(tx, "가온상사")?;
        let vals = vals! { "name" => "의자", "partner_id" => partner, "user_id" => office.ann };
        tx.create(MODEL, vals)
    })?;
    plan(&office, planned, "전화", 1)?;
    let mut browser = office.browser(office.ann)?;
    browser.visit("list/crm.step?facets=")?;
    let row = |name: &str| {
        let at = cells(&browser, "name").iter().position(|it| it == name);
        ["who", "next_step"].map(|field| cells(&browser, field)[at.unwrap()].clone())
    };
    assert_eq!(row("문의"), ["새 회사", "다음 행동 없음"]);
    assert_eq!(row("의자"), ["가온상사", "전화"]);
    Ok(())
}
