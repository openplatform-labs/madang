use crate::office::{OFFICE, find, office};
use mbase::{Json, Res};
use mkernel::*;
use mui::testing::{Browser, open, user};
use mui::{App, FormView, ListView, Module, Screens, Section};

const OUT: &str = env!("CARGO_TARGET_TMPDIR");

fn hits(app: &App, user: i64, words: &str, limit: i64) -> Res<Vec<Json>> {
    let mut browser = Browser::of(app, user)?;
    let args = Json::obj(vec![
        ("query", Json::from(words)),
        ("limit", Json::from(limit)),
    ]);
    let hits = browser.call("commandSearch", args)?;
    browser.save(OUT, &format!("command_{}", words.chars().count()))?;
    Ok(hits.as_arr().unwrap().to_vec())
}

fn labels(hits: &[Json]) -> Vec<String> {
    let label = |hit: &Json| hit.str("label").unwrap().to_string();
    hits.iter().map(label).collect()
}

fn found(app: &App, user: i64, words: &str) -> Res<Vec<String>> {
    Ok(labels(&hits(app, user, words, 12)?))
}

#[test]
fn without_words_it_suggests_the_screens_of_the_user() -> Res<()> {
    let office = office()?;
    assert_eq!(
        found(&office.app, office.clerk, " ")?,
        ["오늘", "진행 주문", "주문", "끝난 주문", "할 일", "거래처"]
    );
    let boss = found(&office.app, office.boss, "")?;
    for only_boss in ["장부 열기", "비밀 장부", "매출 보고"] {
        assert!(boss.iter().any(|label| label == only_boss), "{only_boss}");
    }
    assert_eq!(hits(&office.app, office.boss, "", 3)?.len(), 3);
    Ok(())
}

#[test]
fn screens_are_found_by_parts_and_initial_consonants() -> Res<()> {
    let office = office()?;
    let app = &office.app;
    let clerk = office.clerk;
    // The whole name comes before a part of one.
    let orders = found(app, clerk, "주문")?;
    assert_eq!(orders[0], "주문");
    assert!(orders.contains(&"끝난 주문".to_string()) && orders.contains(&"새 주문".to_string()));
    assert_eq!(found(app, clerk, "ㄱㄹㅊ")?[0], "거래처");
    assert_eq!(found(app, clerk, "ㅅㅈㅁ")?[0], "새 주문");
    assert_eq!(found(app, clerk, "새주문")?[0], "새 주문");
    // Words in any order, also those of the stage.
    assert_eq!(found(app, clerk, "업무 진행")?, ["진행 주문"]);
    assert!(found(app, clerk, "없는화면")?.is_empty());
    Ok(())
}

#[test]
fn new_documents_are_offered_to_those_who_may_make_them() -> Res<()> {
    let office = office()?;
    let app = &office.app;
    let clerk = hits(app, office.clerk, "새", 12)?;
    // No new task, which a clerk only reads, and no new secret.
    assert_eq!(labels(&clerk), ["새 주문", "새 거래처"]);
    assert_eq!(clerk[0].str("kind")?, "new");
    assert_eq!(
        clerk[0].str("id")?,
        "form/office.order/new?from=office.order"
    );
    let boss = found(app, office.boss, "새")?;
    assert!(boss.contains(&"새 할 일".to_string()) && boss.contains(&"새 비밀".to_string()));
    Ok(())
}

#[test]
fn records_are_found_by_what_the_user_may_see() -> Res<()> {
    let office = office()?;
    let app = &office.app;
    let by_name = hits(app, office.clerk, "ㄴㄹ", 12)?;
    let first = &by_name[0];
    assert_eq!(first.str("label")?, "누리상사");
    assert_eq!(first.str("kind")?, "record");
    assert_eq!(first.str("detail")?, "거래처");
    let id = find(app, "office.customer", "누리상사")?;
    let place = format!("form/office.customer/{id}?from=office.customer");
    assert_eq!(first.str("id")?, place);
    // Its orders come with the reason, and each only once though they are in two lists.
    let order = by_name.iter().find(|hit| hit.str("label").unwrap() == "S7");
    assert_eq!(order.unwrap().str("detail")?, "주문 · 누리상사");
    assert_eq!(by_name.len(), 8);

    // The boss finds the secrets; a clerk gets no sign of them.
    assert_eq!(found(app, office.boss, "그림자")?, ["그림자", "X1"]);
    assert!(found(app, office.clerk, "그림자")?.is_empty());
    assert_eq!(found(app, office.boss, "비싸게")?, ["누리상사"]);
    assert!(found(app, office.clerk, "비싸게")?.is_empty());
    assert!(found(app, office.clerk, "비밀")?.is_empty());
    Ok(())
}

#[test]
fn screens_leave_room_for_records() -> Res<()> {
    let office = office()?;
    office.app.run(&Ctx::system(), |tx| {
        for number in 0..5 {
            let name = format!("주문 많은 곳 {number}");
            tx.create("office.customer", vals! { "name" => name })?;
        }
        Ok(())
    })?;
    let hits = hits(&office.app, office.clerk, "주문", 6)?;
    let kinds = |kind: &str| {
        hits.iter()
            .filter(|hit| hit.str("kind").unwrap() == kind)
            .count()
    };
    assert_eq!(hits.len(), 6);
    assert_eq!(kinds("record"), 3);
    Ok(())
}

#[test]
fn a_hit_leads_to_its_address() -> Res<()> {
    let office = office()?;
    let mut browser = Browser::of(&office.app, office.clerk)?;
    browser.press("shell", "root", "onCommand", &[("id", "home")])?;
    assert_eq!(browser.location(), "home");
    // The list of hits may be old, or the id made up.
    for id in ["list/office.book", "list/nowhere", "nonsense"] {
        browser.press("shell", "root", "onCommand", &[("id", id)])?;
        let title = browser.component("main", "header").unwrap().str("title")?;
        assert_eq!(title, "찾을 수 없습니다", "{id}");
    }
    Ok(())
}

/// Customers are also found by the names of the people there, but not by those of a secret one.
const PEOPLE: Module = Module {
    models: |b: &mut Builder| {
        b.model("office.person", "사람")
            .field("name", text("이름").required())
            .field("is_secret", boolean("비공개"))
            .field("customer_id", many2one("거래처", "office.customer"))
            .permit("office.clerk", "r", field("is_secret").eq(false))
            .done()?;
        b.extend("office.customer")
            .field(
                "person_ids",
                one2many("사람들", "office.person", "customer_id"),
            )
            .search_by(&["name", "person_ids.name"])
            .done()
    },
    screens: |_: &mut Screens| {},
    admin: mui::no_screens,
};

#[test]
fn a_record_is_found_by_what_is_in_one_of_its_lines() -> Res<()> {
    let app = open(&[OFFICE, PEOPLE])?;
    app.run(&Ctx::system(), |tx| {
        let customer = tx.create("office.customer", vals! { "name" => "누리상사" })?;
        for (name, is_secret) in [("이누리", false), ("한과장", false), ("한비밀", true)] {
            let person = vals! {
                "name" => name,
                "is_secret" => is_secret,
                "customer_id" => customer,
            };
            tx.create("office.person", person)?;
        }
        Ok(())
    })?;
    let clerk = user(&app, "clerk", &["office.clerk"])?;
    let found = hits(&app, clerk, "한", 12)?;
    assert_eq!(labels(&found), ["누리상사"]);
    assert_eq!(found[0].str("detail")?, "거래처 · 이누리, 한과장");
    assert!(hits(&app, clerk, "한비밀", 12)?.is_empty());
    Ok(())
}

/// Boxes belong to a customer and are found by his barcode too.
const BOXES: Module = Module {
    models: |b: &mut Builder| {
        b.extend("office.customer")
            .field("barcode", text("바코드"))
            .search_by(&["name", "barcode"])
            .done()?;
        b.model("office.box", "상자")
            .field("name", text("이름").required())
            .field("owner_id", many2one("거래처", "office.customer"))
            .search_by(&["name", "owner_id.barcode"])
            .permit("office.clerk", "r", Domain::All)
            .done()
    },
    screens: |s: &mut Screens| {
        s.list(
            ListView::new("office.box", "상자")
                .stage("work")
                .columns(&["name"]),
        );
        s.form(FormView::new("office.box").section(Section::new("main", "상자").fields(&["name"])));
    },
    admin: mui::no_screens,
};

#[test]
fn a_scanned_code_leads_to_the_record_that_has_it() -> Res<()> {
    let app = open(&[OFFICE, BOXES])?;
    app.run(&Ctx::system(), |tx| {
        for (name, barcode) in [("누리상사", "880001"), ("한빛상사", "8800012")] {
            let customer = vals! { "name" => name, "barcode" => barcode };
            let customer = tx.create("office.customer", customer)?;
            for number in 1..4 {
                let vals = vals! { "name" => format!("{number}호"), "owner_id" => customer };
                tx.create("office.box", vals)?;
            }
        }
        Ok(())
    })?;
    let clerk = user(&app, "clerk", &["office.clerk"])?;
    let found = hits(&app, clerk, " 880001 ", 12)?;
    assert_eq!(labels(&found[..1]), ["누리상사"]);
    assert_eq!(found[0].str("detail")?, "거래처 · 880001");
    assert_eq!(found.len(), 8, "what only has to do with it comes later");
    // A name comes before a code.
    app.run(&Ctx::system(), |tx| {
        tx.create("office.customer", vals! { "name" => "880001" })
    })?;
    let found = hits(&app, clerk, "880001", 12)?;
    assert_eq!(labels(&found[..2]), ["880001", "누리상사"]);
    Ok(())
}

#[test]
fn only_the_first_words_count() -> Res<()> {
    let office = office()?;
    let eight = "누리상사 ".repeat(8);
    let known = found(&office.app, office.clerk, &eight)?;
    assert!(known.contains(&"누리상사".to_string()));
    let words = format!("{eight}{}", "없는말 ".repeat(20_000));
    assert_eq!(found(&office.app, office.clerk, &words)?, known);
    Ok(())
}
