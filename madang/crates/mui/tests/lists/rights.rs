//! What a user who may not see everything gets to know.

use crate::demo::*;
use mbase::{Json, Res};
use mkernel::*;
use mui::{Module, Screens};

#[test]
fn rows_and_sums_leave_out_what_the_user_may_not_see() -> Res<()> {
    let demo = Demo::new();
    let mut clerk = demo.clerk();
    let mut boss = demo.boss();
    for browser in [&mut clerk, &mut boss] {
        browser.visit("list/demo.job?sort=name.asc")?;
    }
    assert_eq!(number(&clerk, "/count"), 5);
    assert_eq!(number(&boss, "/count"), 6);
    assert_eq!(text_at(&clerk, "/totals/total"), "₩700 · $5.50");
    assert_eq!(text_at(&boss, "/totals/total"), "₩8,700 · $5.50");
    Ok(())
}

#[test]
fn a_hidden_field_leaves_no_trace() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    let mut said = String::new();
    for location in [
        "list/demo.job",
        "list/demo.job?group=state",
        "list/demo.stages",
    ] {
        for message in browser.visit(location)? {
            said.push_str(&message.to_string());
        }
    }
    for word in ["cost", "원가", "뒷말", "비쌈", "dear", "5,000", "5000"] {
        assert!(!said.contains(word), "{word}");
    }
    let mut browser = demo.boss();
    browser.visit("list/demo.job?facets=dear&group=cost")?;
    assert_eq!(text_at(&browser, "/totals/cost"), "5,000");
    Ok(())
}

#[test]
fn a_search_does_not_look_into_hidden_fields() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    // The words are also looked for in `remark`, but not for the clerk.
    let remarks = "list/demo.job?q=%EB%92%B7%EB%A7%90";
    browser.visit(remarks)?;
    assert_eq!(number(&browser, "/count"), 0);
    let filter = browser.component("main", "filter").unwrap();
    assert_eq!(filter.str("placeholder")?, "번호, 거래처");
    let mut boss = demo.boss();
    boss.visit(remarks)?;
    assert_eq!(number(&boss, "/count"), 6);
    // The name of a partner that the clerk may not read isn't found either.
    browser.visit("list/demo.job?q=%EB%B9%84%EB%B0%80")?;
    assert_eq!(number(&browser, "/count"), 0);
    Ok(())
}

/// Some tags are secret, also for those who see the job that has them.
const SECRET_TAGS: Module = Module {
    models: |b: &mut Builder| {
        b.extend("demo.tag")
            .field("is_secret", boolean("비공개"))
            .restrict("r", field("is_secret").eq(false))
            .done()
    },
    screens: |_: &mut Screens| {},
    admin: mui::no_screens,
};

#[test]
fn the_name_of_a_hidden_tag_is_not_on_the_list() -> Res<()> {
    let demo = Demo::with(&[MODULE, SECRET_TAGS]);
    demo.run(|tx| {
        let open = tx.create("demo.tag", vals! { "name" => "단골" })?;
        let secret = vals! { "name" => "체납자", "is_secret" => true };
        let secret = tx.create("demo.tag", secret)?;
        let job = add(tx, &JOBS[0])?;
        tx.set("demo.job", job, "tag_ids", vec![open, secret])
    })?;
    let mut browser = demo.clerk();
    for location in ["list/demo.job", "list/demo.stages"] {
        let said = format!("{:?}", browser.visit(location)?);
        assert!(said.contains("단골") && !said.contains("체납자"), "{said}");
    }
    Ok(())
}

#[test]
fn a_list_is_not_there_for_who_may_not_read_its_model() -> Res<()> {
    let demo = Demo::new();
    let guest = mui::testing::user(&demo.app, "guest", &["base.user"])?;
    let mut browser = mui::testing::Browser::of(&demo.app, guest)?;
    browser.visit("list/demo.job")?;
    assert!(is_error_page(&browser));
    let page = browser.component("main", "header").unwrap().to_string();
    browser.visit("list/demo.nothing")?;
    let other = browser.component("main", "header").unwrap().to_string();
    assert_eq!(page, other);
    // Nor through an event.
    let here = Json::obj(vec![("here", Json::from("list/demo.job"))]);
    let answer = browser.act("list.query", here)?;
    assert!(!format!("{answer:?}").contains("김가네"));
    assert!(is_error_page(&browser));
    Ok(())
}

#[test]
fn a_row_that_is_gone_and_one_that_is_hidden_get_the_same_answer() -> Res<()> {
    let demo = Demo::new();
    let hidden = demo.id("숨은 것").to_string();
    let mut browser = demo.clerk();
    let mut words = Vec::new();
    for id in ["9999999", hidden.as_str()] {
        browser.visit("list/demo.job")?;
        browser.press("main", "table", "onOpen", &[("id", id)])?;
        words.push(browser.notice());
        assert_eq!(browser.location(), "list/demo.job");
    }
    assert_eq!(words[0], words[1]);
    assert!(
        words[0].starts_with("찾는 문서가 없습니다."),
        "{}",
        words[0]
    );
    for id in ["0", "-1", "abc", ""] {
        browser.press("main", "table", "onOpen", &[("id", id)])?;
        assert_eq!(browser.status, 200);
        assert_eq!(browser.notice(), "찾는 화면이 없습니다.");
    }
    Ok(())
}

#[test]
fn a_button_for_a_new_record_needs_the_right_to_make_one() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job")?;
    let label = browser.component("main", "new").unwrap().str("label")?;
    assert_eq!(label, "새로 만들기");
    // There is no form for parts.
    browser.visit("list/demo.part")?;
    assert!(browser.component("main", "new").is_none());
    let table = browser.component("main", "table").unwrap();
    assert!(table.get("onOpen").is_none());
    Ok(())
}
