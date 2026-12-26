use crate::office::{OFFICE, find, office, stored};
use mbase::{Json, Res};
use mkernel::*;
use mui::testing::{Browser, open, user};
use mui::{Button, Module, Queue, Screens, Stat, StatValue};

const OUT: &str = env!("CARGO_TARGET_TMPDIR");

/// The components of one kind on the home screen.
fn all(browser: &Browser, kind: &str) -> Vec<Json> {
    let mut found = Vec::new();
    for name in ["stat", "queue"] {
        for number in 1..20 {
            let id = match number {
                1 => name.to_string(),
                number => format!("{name}_{number}"),
            };
            if let Some(part) = browser.component("main", &id) {
                found.push(part.clone());
            }
        }
    }
    found.retain(|part| part.str("component").unwrap() == kind);
    found
}

fn labels(browser: &Browser, kind: &str, key: &str) -> Vec<String> {
    let parts = all(browser, kind);
    parts
        .iter()
        .map(|part| part.str(key).unwrap().to_string())
        .collect()
}

fn press(browser: &mut Browser, queue: &str, id: i64, action: &str) -> Res<Vec<Json>> {
    let context = Json::obj(vec![
        ("here", Json::from("home")),
        ("queue", Json::from(queue)),
        ("id", Json::from(id.to_string())),
        ("action", Json::from(action)),
    ]);
    browser.act("record.action", context)
}

#[test]
fn everybody_sees_the_work_and_the_figures_that_are_theirs() -> Res<()> {
    let office = office()?;
    let clerk = Browser::of(&office.app, office.clerk)?;
    assert_eq!(
        clerk.data("main", "/today").as_str(),
        Some("2026년 12월 24일 목요일")
    );
    assert_eq!(
        labels(&clerk, "WorkQueue", "title"),
        ["확정할 주문", "끝낼 주문", "할 일"]
    );
    assert_eq!(
        labels(&clerk, "StatTile", "label"),
        ["주문 합계", "초안", "목표", "고장"]
    );
    let boss = Browser::of(&office.app, office.boss)?;
    assert_eq!(labels(&boss, "WorkQueue", "title").len(), 4);
    assert_eq!(labels(&boss, "StatTile", "label").len(), 6);
    clerk.save(OUT, "home_clerk")?;
    boss.save(OUT, "home_boss")
}

/// Work of the second stage, declared before another one of the first stage.
const MORE: Module = Module {
    models: |_| Ok(()),
    screens: |s: &mut Screens| {
        s.queue(Queue::new("greet", "인사할 거래처", "office.customer").groups(&["office.boss"]));
        s.queue(Queue::new("last", "마지막 주문", "office.order"));
        s.stat(Stat::count("people", "거래처", "office.customer"));
        s.stat(Stat::computed("loose", "단계 없음", |_| {
            Ok(Some(StatValue::default()))
        }));
        s.stat(Stat::computed("early", "업무", |_| Ok(Some(StatValue::default()))).stage("work"));
    },
    admin: mui::no_screens,
};

#[test]
fn the_work_stands_in_the_order_of_the_rail_for_those_who_do_it() -> Res<()> {
    let app = open(&[OFFICE, MORE])?;
    let boss = user(&app, "boss", &["office.boss"])?;
    let clerk = user(&app, "clerk", &["office.clerk"])?;
    let boss = Browser::of(&app, boss)?;
    let titles = labels(&boss, "WorkQueue", "title");
    assert_eq!(titles[titles.len() - 2..], ["마지막 주문", "인사할 거래처"]);
    let stats = labels(&boss, "StatTile", "label");
    let place = |name: &str| stats.iter().position(|label| label == name).unwrap();
    assert!(place("업무") < place("거래처") && place("거래처") < place("단계 없음"));

    // The clerk sees the list, but this is not the work of a clerk, not even by hand.
    let mut clerk = Browser::of(&app, clerk)?;
    assert!(!labels(&clerk, "WorkQueue", "title").contains(&"인사할 거래처".to_string()));
    press(&mut clerk, "greet", 1, "none")?;
    assert_eq!(clerk.notice(), "찾는 할 일이 없습니다.");
    clerk.visit("list/office.customer")?;
    assert_eq!(clerk.status, 200);
    Ok(())
}

#[test]
fn a_decision_comes_first_and_what_is_done_last() -> Res<()> {
    const URGENT: Module = Module {
        models: |_| Ok(()),
        screens: |s: &mut Screens| s.change_queue("greet", Queue::first),
        admin: mui::no_screens,
    };
    let app = open(&[OFFICE, MORE, URGENT])?;
    let boss = user(&app, "boss", &["office.boss"])?;
    app.run(&Ctx::system(), |tx| {
        let won = tx.create("res.currency", vals! { "name" => "KRW" })?;
        let nuri = tx.create("office.customer", vals! { "name" => "누리상사" })?;
        let vals =
            vals! { "name" => "A", "customer_id" => nuri, "currency_id" => won, "state" => "open" };
        tx.create("office.order", vals)
    })?;
    let boss = Browser::of(&app, boss)?;
    let titles = |part: &str| {
        let part = boss.component("main", part).unwrap();
        let ids = part.arr("children").unwrap().iter();
        ids.map(|id| {
            let queue = boss.component("main", id.as_str().unwrap()).unwrap();
            queue.str("title").unwrap().to_string()
        })
        .collect::<Vec<String>>()
    };
    let expected = ["인사할 거래처", "끝낼 주문", "마지막 주문"];
    assert_eq!(titles("queues"), expected);
    assert!(titles("idle").contains(&"확정할 주문".to_string()));
    Ok(())
}

#[test]
fn what_has_to_be_set_up_stands_before_all_other_figures() -> Res<()> {
    const SETUP: Module = Module {
        models: |_| Ok(()),
        screens: |s: &mut Screens| {
            let shown = |_: &mut Tx| Ok(Some(StatValue::default()));
            s.stat(Stat::computed("setup", "우리 회사", shown).first());
        },
        admin: mui::no_screens,
    };
    let app = open(&[OFFICE, SETUP])?;
    let boss = user(&app, "boss", &["office.boss"])?;
    let boss = Browser::of(&app, boss)?;
    assert_eq!(labels(&boss, "StatTile", "label")[0], "우리 회사");
    Ok(())
}

/// For the customer without a name the same step is another thing.
const WORDS: Module = Module {
    models: |_| Ok(()),
    screens: |s: &mut Screens| {
        s.button(
            "office.order",
            "finish",
            Button::new()
                .label_when(field("name").eq("nobody"), "아무도")
                .label_when(field("customer_id").is_empty(), "정리"),
        );
        s.change_form("office.order", |form| form.next("finish"));
        s.change_queue("finish", |queue| Queue {
            title: "마칠 것".to_string(),
            ..queue
        });
    },
    admin: mui::no_screens,
};

#[test]
fn a_button_says_what_the_action_is_for_this_record() -> Res<()> {
    let app = open(&[OFFICE, WORDS])?;
    let clerk = user(&app, "clerk", &["office.clerk"])?;
    let ids = app.run(&Ctx::system(), |tx| {
        let won = tx.create("res.currency", vals! { "name" => "KRW" })?;
        let nuri = tx.create("office.customer", vals! { "name" => "누리상사" })?;
        let mut ids = Vec::new();
        for (name, customer) in [("A", Value::Ref(nuri)), ("B", Value::Null)] {
            let vals = vals! { "name" => name, "customer_id" => customer, "currency_id" => won, "state" => "open" };
            ids.push(tx.create("office.order", vals)?);
        }
        Ok(ids)
    })?;
    let mut browser = Browser::of(&app, clerk)?;
    for (place, id, label) in [(0, ids[0], "완료"), (1, ids[1], "정리")] {
        browser.visit("home")?;
        let titles = labels(&browser, "WorkQueue", "title");
        assert!(titles.contains(&"마칠 것".to_string()));
        let at = format!("/queues/finish/items/{place}/action/label");
        assert_eq!(browser.data("main", &at).as_str(), Some(label));
        browser.visit(&format!("form/office.order/{id}"))?;
        let button = browser.component("main", "run_finish").unwrap();
        assert_eq!(button.str("label")?, label);
    }
    Ok(())
}

/// Orders of several people, with two things to do on each.
const SHARED: Module = Module {
    models: |b: &mut Builder| {
        b.extend("office.order")
            .field("user_id", many2one("담당자", "res.users"))
            .done()
    },
    screens: |s: &mut Screens| {
        s.queue(
            Queue::new("all", "모든 주문", "office.order")
                .second("customer_id.name")
                .owner("user_id")
                .action("confirm")
                .action("finish"),
        );
    },
    admin: mui::no_screens,
};

#[test]
fn a_queue_names_other_owners_and_offers_the_first_action_that_can_run() -> Res<()> {
    let app = open(&[OFFICE, SHARED])?;
    let clerk = user(&app, "clerk", &["office.clerk"])?;
    let other = user(&app, "other", &["office.clerk"])?;
    app.run(&Ctx::system(), |tx| {
        let won = tx.create("res.currency", vals! { "name" => "KRW" })?;
        let nuri = tx.create("office.customer", vals! { "name" => "누리상사" })?;
        for (name, customer, owner, state) in [
            ("A", Some(nuri), Some(clerk), "draft"),
            ("B", Some(nuri), Some(other), "open"),
            ("C", None, Some(other), "done"),
            ("D", None, None, "draft"),
        ] {
            let vals = vals! {
                "name" => name, "customer_id" => customer, "currency_id" => won,
                "user_id" => owner, "state" => state,
            };
            tx.create("office.order", vals)?;
        }
        Ok(())
    })?;
    let browser = Browser::of(&app, clerk)?;
    let items = browser.data("main", "/queues/all/items");
    let mut seen = Vec::new();
    for item in items.as_arr().unwrap() {
        let sub = item.str("sub").unwrap_or("");
        let action = item
            .get("action")
            .map_or("", |action| action.str("id").unwrap());
        seen.push((item.str("title")?, sub, action));
    }
    let expected = [
        ("A", "누리상사", "confirm"),
        ("B", "누리상사 · other", "finish"),
        ("C", "other", ""),
        ("D", "", "confirm"),
    ];
    assert_eq!(seen, expected);
    Ok(())
}

/// The Back button brings another page while a question about the old one is still open.
#[test]
fn another_page_takes_the_dialog_away() -> Res<()> {
    let office = office()?;
    let mut browser = Browser::of(&office.app, office.clerk)?;
    let id = find(&office.app, "office.order", "S7")?;
    press(&mut browser, "confirm", id, "confirm")?;
    assert!(browser.has("dialog"));
    browser.visit("list/office.order")?;
    assert!(!browser.has("dialog"));
    assert_eq!(browser.location(), "list/office.order");
    Ok(())
}

#[test]
fn a_queue_shows_the_first_records_with_what_comes_next() -> Res<()> {
    let office = office()?;
    let browser = Browser::of(&office.app, office.clerk)?;
    assert_eq!(
        browser.data("main", "/queues/confirm/count").as_int(),
        Some(7)
    );
    let items = browser.data("main", "/queues/confirm/items");
    let items = items.as_arr().unwrap();
    assert_eq!(items.len(), 5);
    // In the order of the list, which is by day.
    let first = &items[0];
    assert_eq!(first.str("title")?, "S7");
    assert_eq!(first.str("sub")?, "누리상사");
    assert_eq!(first.str("amount")?, "₩1,000");
    assert_eq!(first.path("/due/text").unwrap().as_str(), Some("1일 지남"));
    assert_eq!(first.path("/due/tone").unwrap().as_str(), Some("bad"));
    assert_eq!(first.path("/action/id").unwrap().as_str(), Some("confirm"));
    let id = find(&office.app, "office.order", "S7")?;
    let place = format!("form/office.order/{id}");
    assert_eq!(first.str("location")?, place);

    // A task has a time, and a clerk may not work on it.
    let task = browser.data("main", "/queues/tasks/items/0");
    assert_eq!(task.path("/due/text").unwrap().as_str(), Some("오늘"));
    assert!(task.get("action").is_none());
    let boss = Browser::of(&office.app, office.boss)?;
    let task = boss.data("main", "/queues/tasks/items/0");
    assert_eq!(task.path("/action/label").unwrap().as_str(), Some("끝냄"));
    Ok(())
}

#[test]
fn what_lies_behind_a_hidden_record_is_blank() -> Res<()> {
    let office = office()?;
    let app = &office.app;
    app.run(&Ctx::system(), |tx| {
        let all = tx.search("office.order", field("name").eq("X1"))?;
        tx.write("office.order", &all, vals! { "state" => "draft" })
    })?;
    for (user, wanted) in [(office.clerk, None), (office.boss, Some("그림자"))] {
        let browser = Browser::of(app, user)?;
        assert_eq!(
            browser.data("main", "/queues/confirm/count").as_int(),
            Some(8)
        );
        app.run(&Ctx::user(user), |tx| {
            let secret = tx.find("office.order", field("name").eq("X1"))?.unwrap();
            let name = mui::format::text(tx, "office.order", secret, "customer_id.name")?;
            assert_eq!(name, wanted.unwrap_or(""));
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn figures_keep_currencies_apart_and_one_that_fails_says_so() -> Res<()> {
    let office = office()?;
    let browser = Browser::of(&office.app, office.clerk)?;
    let at = |path: &str| browser.data("main", path);
    assert_eq!(at("/stats/total/value").as_str(), Some("₩7,000 · $5.50"));
    assert_eq!(at("/stats/count/value").as_str(), Some("7건"));
    assert_eq!(
        at("/stats/count/location").as_str(),
        Some("list/office.order?facets=state:draft")
    );
    assert_eq!(at("/stats/best/value").as_str(), Some("₩1,000 · $1,000.00"));
    assert_eq!(at("/stats/best/trend").as_arr().map(|it| it.len()), Some(2));
    // The clerk may see the figure but not where it leads.
    assert!(at("/stats/best/location").is_null());
    let boss = Browser::of(&office.app, office.boss)?;
    assert_eq!(
        boss.data("main", "/stats/best/location").as_str(),
        Some("report/office.sales")
    );
    assert_eq!(at("/stats/broken/value").as_str(), Some("-"));
    let books = office
        .app
        .run(&Ctx::system(), |tx| tx.count("office.book", Domain::All))?;
    assert_eq!(books, 1);
    Ok(())
}

#[test]
fn an_action_runs_at_once_and_the_queues_follow() -> Res<()> {
    let office = office()?;
    let mut browser = Browser::of(&office.app, office.clerk)?;
    let id = find(&office.app, "office.order", "X1")?;
    let adds = [("id", id.to_string()), ("action", "finish".to_string())];
    let adds = adds.each_ref().map(|(key, value)| (*key, value.as_str()));
    browser.press("main", "queue_2", "onAction", &adds)?;
    assert_eq!(stored(&office.app, "office.order", id, "state")?, "done");
    assert_eq!(
        browser.data("main", "/queues/finish/count").as_int(),
        Some(0)
    );
    assert_eq!(browser.location(), "home");
    assert_eq!(browser.notice(), "'X1' 처리했습니다.");
    // Pressed again on a screen that is old: nothing happens, and the screen is right again.
    press(&mut browser, "finish", id, "finish")?;
    assert!(browser.notice().contains("지금 상태에서"));
    assert_eq!(
        browser.data("main", "/queues/finish/count").as_int(),
        Some(0)
    );
    browser.save(OUT, "home_action")
}

#[test]
fn an_action_with_a_question_asks_first() -> Res<()> {
    let office = office()?;
    let app = &office.app;
    let mut browser = Browser::of(app, office.clerk)?;
    let id = find(app, "office.order", "S7")?;
    press(&mut browser, "confirm", id, "confirm")?;
    assert_eq!(stored(app, "office.order", id, "state")?, "draft");
    let root = browser.component("dialog", "root").unwrap();
    assert_eq!(root.str("title")?, "주문을 확정할까요?");
    assert_eq!(browser.data("dialog", "/subject").as_str(), Some("S7"));

    browser.press("dialog", "cancel", "action", &[])?;
    assert!(!browser.has("dialog"));
    assert_eq!(stored(app, "office.order", id, "state")?, "draft");

    press(&mut browser, "confirm", id, "confirm")?;
    browser.press("dialog", "yes", "action", &[])?;
    assert!(!browser.has("dialog"));
    assert_eq!(stored(app, "office.order", id, "state")?, "open");
    assert_eq!(browser.notice(), "주문을 확정했습니다.");
    assert_eq!(
        browser.data("main", "/queues/confirm/count").as_int(),
        Some(6)
    );
    // The rail counts the drafts of the list too.
    assert_eq!(
        browser.data("shell", "/rail/1/children/0/count").as_int(),
        Some(6)
    );

    // Somebody else was quicker than the answer.
    let next = find(app, "office.order", "S6")?;
    press(&mut browser, "confirm", next, "confirm")?;
    app.run(&Ctx::system(), |tx| {
        tx.write("office.order", &[next], vals! { "state" => "done" })
    })?;
    browser.press("dialog", "yes", "action", &[])?;
    assert!(!browser.has("dialog"));
    assert!(browser.notice().contains("지금 상태에서"));
    assert_eq!(
        browser.data("main", "/queues/confirm/count").as_int(),
        Some(5)
    );
    browser.save(OUT, "home_question")
}

#[test]
fn a_queue_runs_its_own_action_on_records_that_the_user_sees_and_nothing_else() -> Res<()> {
    let office = office()?;
    let app = &office.app;
    let mut browser = Browser::of(app, office.clerk)?;
    let order = find(app, "office.order", "X1")?;
    let book = find(app, "office.book", "비밀 누리")?;
    let mut answers = Vec::new();
    for (queue, id, action) in [
        ("finish", order, "confirm"),
        ("nowhere", order, "finish"),
        ("book", book, ""),
        ("book", book, "finish"),
    ] {
        press(&mut browser, queue, id, action)?;
        answers.push(browser.notice());
    }
    assert!(
        answers.iter().all(|it| it == "찾는 할 일이 없습니다."),
        "{answers:?}"
    );
    press(&mut browser, "finish", 999, "finish")?;
    assert_eq!(
        browser.notice(),
        "찾는 문서가 없습니다. 지워졌거나 볼 권한이 없습니다."
    );
    assert_eq!(stored(app, "office.order", order, "state")?, "open");
    Ok(())
}

#[test]
fn without_any_work_there_is_a_hint() -> Res<()> {
    fn no_screens(_: &mut mui::Screens) {}
    fn no_models(_: &mut Builder) -> Res<()> {
        Ok(())
    }
    let app = mui::testing::open(&[mui::Module {
        models: no_models,
        screens: no_screens,
        admin: mui::no_screens,
    }])?;
    let user = mui::testing::user(&app, "guest", &[])?;
    // Without a group the user may not even read the company, and still has a frame.
    let browser = Browser::of(&app, user)?;
    assert_eq!(browser.data("shell", "/company").as_str(), Some("내 회사"));
    assert_eq!(browser.data("shell", "/user").as_str(), Some("guest"));
    assert!(browser.component("main", "hint").is_some());
    browser.save(OUT, "home_empty")
}
