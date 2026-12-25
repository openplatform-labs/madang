//! Cards in columns, and what happens when they are moved.

use crate::demo::*;
use mbase::{Json, Res};
use mkernel::*;
use mui::testing::Browser;

/// `label: card card ..` for each column.
fn columns(browser: &Browser) -> Vec<String> {
    let columns = browser.data("main", "/board");
    let columns = columns.as_arr().unwrap_or(&[]);
    columns
        .iter()
        .map(|column| {
            let mut words = vec![format!("{}:", column.str("label").unwrap())];
            for card in column.arr("cards").unwrap() {
                words.push(card.str("title").unwrap().to_string());
            }
            words.join(" ")
        })
        .collect()
}

fn move_card(browser: &mut Browser, demo: &Demo, card: &str, way: [&str; 2], after: &str) {
    let id = demo.id(card).to_string();
    let after = if after.is_empty() {
        String::new()
    } else {
        demo.id(after).to_string()
    };
    let [from, to] = way;
    let adds = [
        ("id", id.as_str()),
        ("from", from),
        ("to", to),
        ("after", &after),
    ];
    browser.press("main", "board", "onMove", &adds).unwrap();
}

#[test]
fn every_option_is_a_column() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job?view=board")?;
    let expected = ["접수: J5 J1 J3", "수리 중: J2", "완료: J4", "취소:"];
    assert_eq!(columns(&browser), expected);
    assert_eq!(text_at(&browser, "/board/0/total"), "₩100 · $5.50");
    // The date counts the days, as it does in the table.
    let card = browser.data("main", "/board/0/cards/1");
    assert_eq!(shown(card.get("badges")), "오늘");
    // No action leads back, and only the boss can finish.
    let locked = |place: usize| browser.data("main", &format!("/board/{place}/locked"));
    assert_eq!(locked(0), Json::Bool(true));
    assert_eq!(locked(1), Json::Null);
    assert_eq!(locked(2), Json::Bool(true));
    browser.save(env!("CARGO_TARGET_TMPDIR"), "board_states")
}

#[test]
fn a_move_runs_the_action_of_the_column() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job?view=board")?;
    move_card(&mut browser, &demo, "J1", ["draft", "open"], "");
    assert_eq!(demo.text("J1", "state"), "open");
    assert_eq!(columns(&browser)[1], "수리 중: J1 J2");
    let mut boss = demo.boss();
    boss.visit("list/demo.job?view=board")?;
    move_card(&mut boss, &demo, "J1", ["open", "done"], "");
    assert_eq!(boss.notice(), "찾아가라고 알리십시오.");
    assert_eq!(demo.text("J1", "state"), "done");
    Ok(())
}

#[test]
fn a_move_asks_the_question_of_its_action() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    // The answer comes from a dialog and has to know what was chosen on the list.
    browser.visit("list/demo.job?view=board&facets=urgent")?;
    assert_eq!(
        columns(&browser),
        ["접수:", "수리 중: J2", "완료:", "취소:"]
    );
    move_card(&mut browser, &demo, "J2", ["open", "lost"], "");
    let root = browser.component("dialog", "root").unwrap();
    assert_eq!(root.str("title")?, "수리를 취소할까요?");
    let way_back = browser.component("dialog", "cancel").unwrap();
    assert_eq!(
        way_back.str("label")?,
        "돌아가기",
        "not the word of the action"
    );
    assert_eq!(columns(&browser)[1], "수리 중: J2");
    browser.press("dialog", "cancel", "action", &[])?;
    assert!(!browser.has("dialog"));
    assert_eq!(demo.text("J2", "state"), "open");

    move_card(&mut browser, &demo, "J2", ["open", "lost"], "");
    browser.press("dialog", "yes", "action", &[])?;
    assert!(!browser.has("dialog"));
    assert_eq!(demo.text("J2", "state"), "lost");
    assert_eq!(
        columns(&browser),
        ["접수:", "수리 중:", "완료:", "취소: J2"]
    );
    browser.save(env!("CARGO_TARGET_TMPDIR"), "board_question")
}

#[test]
fn a_refused_move_shows_the_card_where_it_is() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.boss();
    browser.visit("list/demo.job?view=board")?;
    let before = columns(&browser);
    // From one end to the other: the workflow wants a repair to be started first.
    for (card, way) in [
        ("J1", ["draft", "done"]),
        ("J4", ["done", "draft"]),
        ("J4", ["done", "lost"]),
        ("J1", ["draft", "gone"]),
        ("J1", ["draft", ""]),
    ] {
        browser.put("main", "/board", Json::Null);
        move_card(&mut browser, &demo, card, way, "");
        assert_ne!(browser.notice(), "", "{card} {way:?}");
        assert_eq!(columns(&browser), before, "{card} {way:?}");
        assert_eq!(text_at(&browser, "/notice"), "-");
    }
    assert_eq!(demo.text("J1", "state"), "draft");
    assert_eq!(demo.text("J4", "state"), "done");
    browser.save(env!("CARGO_TARGET_TMPDIR"), "board_refused")
}

#[test]
fn stale_and_unknown_cards_are_not_moved() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job?view=board")?;
    demo.change("J1", vals! { "state" => "lost" });
    move_card(&mut browser, &demo, "J1", ["draft", "open"], "");
    assert!(
        browser.notice().contains("다른 사람"),
        "{}",
        browser.notice()
    );
    assert_eq!(columns(&browser)[3], "취소: J1");
    // Hidden, left out by the list, and gone.
    for card in ["숨은 것", "없는 것"] {
        move_card(&mut browser, &demo, card, ["draft", "open"], "");
        assert_eq!(demo.text(card, "state"), "draft");
    }
    let hidden = demo.id("숨은 것").to_string();
    let mut words = Vec::new();
    for id in [hidden.as_str(), "777777"] {
        let adds = [("id", id), ("from", "draft"), ("to", "open"), ("after", "")];
        browser.press("main", "board", "onMove", &adds)?;
        words.push(browser.notice());
    }
    assert_eq!(words[0], words[1]);
    let adds = [
        ("id", "x"),
        ("from", "draft"),
        ("to", "open"),
        ("after", ""),
    ];
    browser.press("main", "board", "onMove", &adds)?;
    assert_eq!(browser.status, 400);
    Ok(())
}

/// Stages 받음, 고침 and 출고, with jobs J1 to J5 in 받음.
fn staged() -> (Demo, [String; 3]) {
    let demo = Demo::new();
    let stages = demo
        .run(|tx| {
            let mut ids = Vec::new();
            for (place, name) in ["받음", "고침", "출고"].iter().enumerate() {
                let vals = vals! {
                    "name" => *name, "sequence" => place, "is_folded" => *name == "출고",
                };
                ids.push(tx.create("demo.stage", vals)?.to_string());
            }
            Ok(ids)
        })
        .unwrap();
    let first: i64 = stages[0].parse().unwrap();
    for name in ["J1", "J2", "J3", "J4", "J5"] {
        demo.change(name, vals! { "stage_id" => first });
    }
    (demo, stages.try_into().unwrap())
}

#[test]
fn a_folded_column_opens_if_all_cards_are_in_it() -> Res<()> {
    let (demo, [_, _, last]) = staged();
    let last: i64 = last.parse().unwrap_or_default();
    let mut browser = demo.clerk();
    let is_folded = |browser: &mut Browser| -> Res<bool> {
        browser.visit("list/demo.stages")?;
        Ok(browser.data("main", "/board/2/folded") == Json::Bool(true))
    };
    demo.change("J1", vals! { "stage_id" => last });
    assert!(is_folded(&mut browser)?);
    for name in ["J2", "J3", "J4", "J5"] {
        demo.change(name, vals! { "stage_id" => last, "total" => 5 });
    }
    assert!(!is_folded(&mut browser)?);
    Ok(())
}

#[test]
fn a_card_shows_what_the_user_may_see() -> Res<()> {
    let (demo, _) = staged();
    let mut browser = demo.clerk();
    browser.visit("list/demo.stages")?;
    assert_eq!(
        columns(&browser),
        ["받음: J1 J2 J3 J4 J5", "고침:", "출고:"]
    );
    assert_eq!(browser.data("main", "/board/2/folded"), Json::Bool(true));
    let card = browser.data("main", "/board/0/cards/1");
    assert_eq!(card.str("sub")?, "박가네");
    assert_eq!(card.str("amount")?, "₩200");
    // The boss also reads the cost here.
    assert_eq!(card.str("note")?, "2026-12-20");
    assert_eq!(shown(card.get("badges")), "급함+수리 중");
    let mut boss = demo.boss();
    boss.visit("list/demo.stages")?;
    // Only the boss sees the hidden job, which has no stage.
    assert_eq!(columns(&boss)[0], "없음: 숨은 것");
    let card = boss.data("main", "/board/1/cards/1");
    assert_eq!(card.str("note")?, "2026-12-20 · 50");
    browser.save(env!("CARGO_TARGET_TMPDIR"), "board_stages")
}

#[test]
fn moving_writes_the_field_and_keeps_the_order_that_users_make() -> Res<()> {
    let (demo, [first, second, _]) = staged();
    let (first, second) = (first.as_str(), second.as_str());
    let mut browser = demo.clerk();
    browser.visit("list/demo.stages")?;
    // All have the same number so far. J5 goes between J2 and J3, then J1 to the end.
    move_card(&mut browser, &demo, "J5", [first, first], "J2");
    assert_eq!(columns(&browser)[0], "받음: J1 J2 J5 J3 J4");
    move_card(&mut browser, &demo, "J1", [first, first], "J4");
    assert_eq!(columns(&browser)[0], "받음: J2 J5 J3 J4 J1");
    move_card(&mut browser, &demo, "J4", [first, first], "");
    assert_eq!(columns(&browser)[0], "받음: J4 J2 J5 J3 J1");
    // To another column, below a card that is there.
    move_card(&mut browser, &demo, "J2", [first, second], "");
    move_card(&mut browser, &demo, "J3", [first, second], "J2");
    move_card(&mut browser, &demo, "J1", [first, second], "J2");
    assert_eq!(columns(&browser)[0], "받음: J4 J5");
    assert_eq!(columns(&browser)[1], "고침: J2 J1 J3");
    // The table has its own order.
    browser.visit("list/demo.stages?view=table")?;
    assert_eq!(column(&browser, "name")[0], "J1");
    Ok(())
}

#[test]
fn cards_that_a_condition_hides_keep_their_places() -> Res<()> {
    let (demo, [first, ..]) = staged();
    let mut browser = demo.clerk();
    browser.visit("list/demo.stages?q=%EA%B9%80%EA%B0%80")?;
    assert_eq!(columns(&browser)[0], "받음: J1 J3");
    move_card(&mut browser, &demo, "J1", [&first, &first], "J3");
    browser.visit("list/demo.stages")?;
    assert_eq!(columns(&browser)[0], "받음: J2 J3 J1 J4 J5");
    Ok(())
}

#[test]
fn a_rule_of_the_model_stops_a_move() -> Res<()> {
    let (demo, [first, second, third]) = staged();
    let mut browser = demo.clerk();
    browser.visit("list/demo.stages")?;
    move_card(&mut browser, &demo, "J5", [&first, &third], "");
    assert_eq!(browser.notice(), "금액이 없으면 출고할 수 없습니다.");
    assert_eq!(columns(&browser)[0], "받음: J1 J2 J3 J4 J5");
    // A column that has gone meanwhile, and one that never was.
    demo.run(|tx| {
        let gone = named(tx, "demo.stage", "고침")?;
        tx.delete("demo.stage", &[gone])
    })?;
    for to in [second.as_str(), "x", "-3", "99999"] {
        move_card(&mut browser, &demo, "J1", [&first, to], "");
        assert_eq!(browser.notice(), "없는 칸입니다.", "{to}");
    }
    assert_eq!(columns(&browser), ["받음: J1 J2 J3 J4 J5", "출고:"]);
    Ok(())
}

#[test]
fn a_full_column_leads_to_the_whole_list() -> Res<()> {
    let demo = Demo::empty();
    demo.run(|tx| {
        let currency = named(tx, "res.currency", "KRW")?;
        let rows = (0..60).map(|number| {
            vals! { "name" => format!("N{number:02}"), "currency_id" => currency }
        });
        tx.create_many("demo.job", rows.collect()).map(|_| ())
    })?;
    let mut browser = demo.clerk();
    browser.visit("list/demo.job?view=board&q=N")?;
    let first = browser.data("main", "/board/0");
    assert_eq!(first.int("count")?, 60);
    assert_eq!(first.arr("cards")?.len(), 50);
    let location = first.str("location")?.to_string();
    assert_eq!(location, "list/demo.job?q=N&facets=state:draft");
    browser.visit(&location)?;
    assert_eq!(number(&browser, "/count"), 60);
    Ok(())
}
