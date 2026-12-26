//! How long a person waits with 200,000 records of one model, in the files of a real program.
//! `cargo test --release -p mui --test lists speed -- --ignored --nocapture`

use crate::demo::*;
use mbase::{Clock, DateTime, Dec, Json, Res};
use mkernel::*;
use mui::testing::Browser;
use mui::*;
use std::path::Path;

const JOBS: usize = 200_000;
/// A person doesn't notice less. The machine of the reader may be slower than this one.
const LIMIT: i64 = 100;
const ROUNDS: usize = 7;

const MODULES: [Module; 2] = [
    MODULE,
    Module {
        models: |_| Ok(()),
        screens: waiting_and_fields,
        admin: mui::no_screens,
    },
];

fn waiting_and_fields(s: &mut Screens) {
    for (id, facet) in [("demo.drafts", "state:draft"), ("demo.urgent", "urgent")] {
        s.queue(
            Queue::new(id, "기다리는 것", "demo.job")
                .facets(&[facet, "late"])
                .sort("date")
                .second("partner_id")
                .amount("total"),
        );
    }
    s.change_form("demo.job", |form| {
        form.section(Section::new("main", "").fields(&["partner_id", "date", "hours", "total"]))
    });
}

/// The middle one of several times in milliseconds.
fn timed<F: FnMut() -> usize>(what: &str, mut work: F) -> i64 {
    let mut times = Vec::new();
    let mut size = 0;
    for _ in 0..ROUNDS {
        let start = mbase::platform::now_millis();
        size = work();
        times.push(mbase::platform::now_millis().saturating_sub(start));
    }
    times.sort();
    let (middle, worst) = (times[ROUNDS / 2], times[ROUNDS - 1]);
    println!(
        "{middle:>5} ms (at most {worst:>4}) {:>4} KB  {what}",
        size / 1024
    );
    middle
}

fn size_of(browser: &Browser, answer: Res<Vec<Json>>) -> usize {
    assert_eq!(browser.status, 200);
    answer.unwrap().iter().map(|it| it.to_string().len()).sum()
}

fn fill(demo: &Demo) -> Res<()> {
    let states = ["draft", "open", "done", "lost"];
    let (partners, stages) = demo.run(|tx| {
        let partners = (0..1_000).map(|number| vals! { "name" => format!("거래처 {number}") });
        let partners = tx.create_many("demo.partner", partners.collect())?;
        let stages = (0..8).map(|number| vals! { "name" => format!("단계 {number}") });
        Ok((partners, tx.create_many("demo.stage", stages.collect())?))
    })?;
    let numbers: Vec<usize> = (0..JOBS).collect();
    for numbers in numbers.chunks(10_000) {
        demo.run(|tx| {
            let won = named(tx, "res.currency", "KRW")?;
            let dollar = named(tx, "res.currency", "USD")?;
            let first = tx.today().add_days(-900)?;
            let mut rows = Vec::new();
            for number in numbers {
                let day = i32::try_from(number % 997).unwrap();
                rows.push(vals! {
                    "name" => format!("J{number:06}"),
                    "partner_id" => partners[number % 1_000],
                    "stage_id" => stages[number % 8],
                    "state" => states[number / 7 % 4],
                    "date" => first.add_days(day)?,
                    "currency_id" => if number % 10 == 0 { dollar } else { won },
                    "total" => Dec::from(i32::try_from(number % 5_000).unwrap()),
                    "is_urgent" => number % 50 == 0,
                    "is_hidden" => number % 100 == 0,
                });
            }
            tx.create_many("demo.job", rows).map(|_| ())
        })?;
    }
    Ok(())
}

const PLACES: [(&str, &str); 19] = [
    ("the home screen", "home"),
    ("a list", "list/demo.job"),
    ("a page far behind", "list/demo.job?offset=150000"),
    ("the last page", "list/demo.job?offset=999999"),
    (
        "sorted by a name behind a link",
        "list/demo.job?sort=partner_id.asc",
    ),
    ("sorted by an amount", "list/demo.job?sort=total.desc"),
    ("a search for a number", "list/demo.job?q=J0999"),
    ("a search that finds nothing", "list/demo.job?q=qqq"),
    (
        "a search for a customer",
        "list/demo.job?q=%EA%B1%B0%EB%9E%98%EC%B2%98%2099",
    ),
    (
        "a search by first consonants",
        "list/demo.job?q=%E3%84%B1%E3%84%B9%E3%85%8A%2099",
    ),
    ("one facet", "list/demo.job?facets=state:draft"),
    (
        "three facets",
        "list/demo.job?facets=state:draft,late,urgent",
    ),
    ("groups by a choice", "list/demo.job?group=state"),
    ("groups by a link", "list/demo.job?group=partner_id"),
    ("groups by the month", "list/demo.job?group=date:month"),
    ("a board by a choice", "list/demo.job?view=board"),
    ("a board by a link", "list/demo.stages"),
    ("a chart", "list/demo.job?view=chart"),
    ("a report", "report/demo.sums"),
];

fn requests(demo: &Demo, browser: &mut Browser, who: &str) -> Vec<String> {
    let mut slow = Vec::new();
    let mut check = |what: &str, took: i64| {
        if took > LIMIT {
            slow.push(format!("{who}: {what}: {took} ms"));
        }
    };
    for (what, location) in PLACES {
        let took = timed(what, || {
            let answer = browser.visit(location);
            size_of(browser, answer)
        });
        check(what, took);
    }
    browser.visit("list/demo.job").unwrap();
    browser.put("main", "/list/offset", Json::from(40i64));
    let took = timed("the second page", || {
        let answer = browser.press("main", "table", "onQuery", &[]);
        size_of(browser, answer)
    });
    check("the second page", took);

    let job = demo.id("J123457");
    let took = timed("opening a form", || {
        let answer = browser.visit(&format!("form/demo.job/{job}"));
        size_of(browser, answer)
    });
    check("opening a form", took);
    let mut hours = 0_i32;
    let took = timed("saving a form", || {
        browser.press("main", "edit", "action", &[]).unwrap();
        hours = hours.saturating_add(1);
        browser.put("main", "/draft/hours", Json::from(hours.to_string()));
        let answer = browser.press("main", "save", "action", &[]);
        size_of(browser, answer)
    });
    check("saving a form", took);
    assert_eq!(demo.text("J123457", "state"), "draft");

    let took = timed("a card moves", || {
        browser.visit("list/demo.stages").unwrap();
        let from = browser.data("main", "/board/0/id");
        let to = browser.data("main", "/board/1/id");
        let card = browser.data("main", "/board/0/cards/0/id");
        let adds = [
            ("id", card.as_str().unwrap()),
            ("from", from.as_str().unwrap()),
            ("to", to.as_str().unwrap()),
            ("after", ""),
        ];
        let answer = browser.press("main", "board", "onMove", &adds);
        size_of(browser, answer)
    });
    check("a card moves, with the board before", took / 2);
    slow
}

#[test]
#[ignore = "takes half a minute in a release build"]
fn nobody_waits_with_200_000_records() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("mui-speed");
    let _ = std::fs::remove_dir_all(&dir);
    let demo = Demo::on_disk(&dir, &MODULES);
    fill(&demo).unwrap();
    let mut slow = Vec::new();
    for (who, mut browser) in [("clerk", demo.clerk()), ("boss", demo.boss())] {
        println!("{who}");
        slow.extend(requests(&demo, &mut browser, who));
    }
    drop(demo);
    let size =
        |name: &str| std::fs::metadata(dir.join(name)).map_or(0, |it| it.len() / 1024 / 1024);
    println!("snapshot {} MB, log {} MB", size("snapshot"), size("wal"));
    let clock = || Clock::fixed(DateTime::from_secs(1_798_070_400).unwrap());
    let start = mbase::platform::now_millis();
    let (registry, _) = mui::declare(&MODULES).unwrap();
    let mut db = Db::open(&dir, registry, clock()).unwrap();
    println!(
        "{:>5} ms start of the program",
        mbase::platform::now_millis() - start
    );
    let start = mbase::platform::now_millis();
    db.checkpoint().unwrap();
    println!(
        "{:>5} ms a new snapshot of {} MB",
        mbase::platform::now_millis() - start,
        size("snapshot")
    );
    drop(db);
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(slow.is_empty(), "{slow:#?}");
}
