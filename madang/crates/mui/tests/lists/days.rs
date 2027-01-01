//! The same records as a table, a board, a schedule and a calendar, and what happens when one is moved in time.

use crate::demo::text_at;
use mbase::{Date, Error, Json, Res};
use mkernel::*;
use mui::testing::{Browser, open, user};
use mui::*;
use std::collections::BTreeSet;

const TASK: &str = "team.task";
const STATES: [&str; 3] = ["open", "busy", "done"];

fn models(b: &mut Builder) -> Res<()> {
    b.group("team.user", "팀", &[]);
    b.group("team.lead", "팀장", &["team.user"]);
    b.group("team.guest", "손님", &[]);
    let states = [("open", "예정"), ("busy", "진행 중"), ("done", "완료")];
    let mine = field("owner_id").eq(me());
    b.model(TASK, "일")
        .field("name", text("이름").required())
        .field("start", date("시작일"))
        .field("due", date("마감일"))
        .field("state", choice("상태", &states).default("open"))
        .field("urgent", boolean("급함"))
        .field("owner_id", many2one("책임자", "res.users"))
        .order("name, id")
        .permit("team.user", "r", Domain::All)
        .permit("team.guest", "r", Domain::All)
        .permit("team.lead", "cu", mine)
        .constraint(&["start", "due"], in_order)
        .done()
}

fn in_order(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let (start, due) = (tx.date(TASK, *id, "start")?, tx.date(TASK, *id, "due")?);
        if start.zip(due).is_some_and(|(start, due)| start > due) {
            return Err(Error::Invalid(
                "'마감일'은 시작일보다 앞설 수 없습니다.".to_string(),
            ));
        }
    }
    Ok(())
}

fn screens(s: &mut Screens) {
    s.stage("team", "팀", StageIcon::Sale);
    s.list(
        ListView::new(TASK, "일")
            .stage("team")
            .columns(&["name", "due", "state"])
            .facet(Facet::new("urgent", "급함", field("urgent").eq(true)))
            .group_by(&["state"])
            .mark(Tone::Bad, field("urgent").eq(true))
            .board(BoardView::by("state").moves(Moves::Write))
            .gantt(
                GanttView::between("start", "due")
                    .group("owner_id")
                    .sort("owner_id, start")
                    .note(&["state"])
                    .sets_aside()
                    .can_move(),
            )
            .calendar(
                CalendarView::on("due")
                    .note(&["owner_id"])
                    .badges(&["state"])
                    .can_move(),
            ),
    );
    s.list(
        ListView::new(TASK, "보기만")
            .named("team.still")
            .stage("team")
            .columns(&["name"])
            .gantt(GanttView::between("start", "due"))
            .calendar(CalendarView::on("due")),
    );
    s.form(
        FormView::new(TASK)
            .section(Section::new("main", "일").fields(&["name", "start", "due"]))
            .locked_when(field("state").eq("done")),
    );
}

const TEAM: Module = Module {
    models,
    screens,
    admin: mui::no_screens,
};

fn day(number: i32) -> Date {
    Date::parse("2026-01-01").unwrap().add_days(number).unwrap()
}

struct Team {
    app: App,
    lead: i64,
    other: i64,
    user: i64,
    guest: i64,
}

/// Every third task has no day, and every third one only the last.
fn team(many: usize) -> Team {
    let app = open(&[TEAM]).unwrap();
    let lead = user(&app, "lead", &["team.lead"]).unwrap();
    let other = user(&app, "other", &["team.lead"]).unwrap();
    let plain = user(&app, "plain", &["team.user"]).unwrap();
    let guest = user(&app, "guest", &["team.guest"]).unwrap();
    app.run(&Ctx::system(), |tx| {
        let mut rows = Vec::new();
        for number in 0..many {
            let first = day(i32::try_from(number % 90).unwrap());
            let mut vals = vals! {
                "name" => format!("일 {number:04}"), "state" => STATES[number % 4 % 3],
                "urgent" => number % 5 == 0,
                "owner_id" => if number % 2 == 0 { lead } else { other },
            };
            if number % 3 > 0 {
                vals = vals.set("due", first.add_days(5)?);
            }
            if number % 3 == 2 {
                vals = vals.set("start", first);
            }
            rows.push(vals);
        }
        tx.create_many(TASK, rows)
    })
    .unwrap();
    Team {
        app,
        lead,
        other,
        user: plain,
        guest,
    }
}

impl Team {
    fn as_(&self, who: i64) -> Browser<'_> {
        Browser::of(&self.app, who).unwrap()
    }

    fn id(&self, number: usize) -> i64 {
        let name = format!("일 {number:04}");
        let found = self.app.run(&Ctx::system(), |tx| {
            tx.find(TASK, field("name").eq(name.as_str()))
        });
        found.unwrap().unwrap()
    }

    fn days(&self, id: i64) -> [String; 2] {
        let found = self.app.run(&Ctx::system(), |tx| {
            Ok([tx.date(TASK, id, "start")?, tx.date(TASK, id, "due")?])
        });
        found
            .unwrap()
            .map(|day| day.map(|day| day.to_string()).unwrap_or_default())
    }
}

fn ids(rows: &[Json]) -> BTreeSet<String> {
    let found: BTreeSet<String> = rows
        .iter()
        .map(|row| row.str("id").unwrap().to_string())
        .collect();
    assert_eq!(found.len(), rows.len(), "one is there twice");
    found
}

/// What each of the four shows for the same conditions.
fn four(browser: &mut Browser, conditions: &str) -> [BTreeSet<String>; 4] {
    let mut table = Vec::new();
    loop {
        let offset = table.len();
        browser
            .visit(&format!(
                "list/{TASK}?view=table&offset={offset}{conditions}"
            ))
            .unwrap();
        let rows = browser.data("main", "/rows");
        let rows = rows.as_arr().unwrap_or(&[]);
        table.extend(rows.iter().cloned());
        if rows.is_empty() || browser.data("main", "/count").to_string() == table.len().to_string()
        {
            break;
        }
    }
    let mut see = |mode: &str| {
        browser
            .visit(&format!("list/{TASK}?view={mode}{conditions}"))
            .unwrap();
        browser.data("main", &format!("/{mode}"))
    };
    let board = see("board");
    let mut cards = Vec::new();
    for column in board.as_arr().unwrap() {
        let shown = column.arr("cards").unwrap();
        assert_eq!(column.int("count").unwrap(), shown.len() as i64);
        cards.extend(shown.iter().cloned());
    }
    let gantt = see("gantt");
    let calendar = see("calendar");
    [
        ids(&table),
        ids(&cards),
        ids(gantt.arr("rows").unwrap()),
        ids(calendar.arr("rows").unwrap()),
    ]
}

fn row(browser: &Browser, mode: &str, id: i64) -> Json {
    let data = browser.data("main", &format!("/{mode}"));
    let rows = data.arr("rows").unwrap();
    let id = id.to_string();
    rows.iter()
        .find(|row| row.str("id").unwrap() == id)
        .cloned()
        .unwrap()
}

/// `from` and `to` are the first and the last day.
fn drag(browser: &mut Browser, mode: &str, id: i64, from: [&str; 2], to: [&str; 2]) {
    let id = id.to_string();
    let adds = [
        ("id", id.as_str()),
        ("fromStart", from[0]),
        ("fromEnd", from[1]),
        ("start", to[0]),
        ("end", to[1]),
    ];
    browser.press("main", mode, "onMove", &adds).unwrap();
}

#[test]
fn all_four_show_the_same_records() {
    let team = team(90);
    for who in [team.lead, team.user, team.guest] {
        let mut browser = team.as_(who);
        for (conditions, many) in [("", 90), ("&facets=urgent", 18), ("&q=001", 11)] {
            let [table, board, gantt, calendar] = four(&mut browser, conditions);
            assert_eq!(table.len(), many, "{conditions}");
            assert_eq!(table, board, "{conditions}");
            assert_eq!(table, gantt, "{conditions}");
            assert_eq!(table, calendar, "{conditions}");
        }
    }
}

#[test]
fn another_view_keeps_what_was_chosen() -> Res<()> {
    let team = team(30);
    let mut browser = team.as_(team.user);
    browser.visit("list/team.task?facets=urgent&q=002")?;
    for mode in ["gantt", "calendar", "board", "table"] {
        browser.press("main", "filter", "onView", &[("view", mode)])?;
        assert!(browser.location().contains("q=002"), "{mode}");
        assert!(browser.location().contains("facets=urgent"), "{mode}");
    }
    browser.press("main", "filter", "onView", &[("view", "calendar")])?;
    assert_eq!(
        browser.data("main", "/calendar").arr("rows")?.len(),
        2,
        "20 and 25"
    );
    Ok(())
}

#[test]
fn a_record_without_a_day_stays_and_one_day_is_a_bar() -> Res<()> {
    let team = team(6);
    let mut browser = team.as_(team.lead);
    browser.visit("list/team.task?view=gantt")?;
    let gantt = browser.component("main", "gantt").unwrap();
    assert_eq!(gantt.path("/aside"), Some(&Json::Bool(true)));
    let none = row(&browser, "gantt", team.id(0));
    assert!(none.get("start").is_none() && none.get("end").is_none());
    assert_eq!(none.str("text")?, "날짜 없음");
    let one = row(&browser, "gantt", team.id(1));
    assert!(one.get("start").is_none());
    assert_eq!(one.str("end")?, "2026-01-07");
    assert_eq!(one.str("text")?, "마감일 2026-01-07");
    assert_eq!(one.str("note")?, "진행 중");
    let both = row(&browser, "gantt", team.id(2));
    assert_eq!(both.str("start")?, "2026-01-03");
    assert_eq!(browser.data("main", "/gantt").str("from")?, "2026-01-03");
    assert_eq!(browser.data("main", "/gantt").str("endLabel")?, "마감일");
    browser.save(env!("CARGO_TARGET_TMPDIR"), "gantt_days")?;
    browser.visit("list/team.task?view=calendar")?;
    let calendar = browser.data("main", "/calendar");
    assert_eq!(calendar.str("label")?, "마감일");
    assert!(row(&browser, "calendar", team.id(0)).get("day").is_none());
    let one = row(&browser, "calendar", team.id(1));
    assert_eq!(one.str("day")?, "2026-01-07");
    assert_eq!(
        one.path("/badges/0/text").unwrap().as_str(),
        Some("진행 중")
    );
    browser.save(env!("CARGO_TARGET_TMPDIR"), "calendar")
}

#[test]
fn moving_writes_the_days() -> Res<()> {
    let team = team(12);
    let id = team.id(8);
    let mut browser = team.as_(team.lead);
    browser.visit("list/team.task?view=gantt")?;
    drag(
        &mut browser,
        "gantt",
        id,
        ["2026-01-09", "2026-01-14"],
        ["2026-01-11", "2026-01-16"],
    );
    assert_eq!(team.days(id), ["2026-01-11", "2026-01-16"]);
    assert_eq!(row(&browser, "gantt", id).str("end")?, "2026-01-16");
    browser.visit("list/team.task?view=calendar")?;
    // The calendar has one day and leaves the other alone, whatever it is told.
    drag(
        &mut browser,
        "calendar",
        id,
        ["", "2026-01-16"],
        ["2026-02-01", "2026-01-20"],
    );
    assert_eq!(team.days(id), ["2026-01-11", "2026-01-20"]);
    drag(&mut browser, "calendar", id, ["", "2026-01-20"], ["", ""]);
    assert_eq!(team.days(id), ["2026-01-11", ""]);
    // From beside the month to a day.
    let none = team.id(0);
    drag(&mut browser, "calendar", none, ["", ""], ["", "2026-03-01"]);
    assert_eq!(team.days(none), ["", "2026-03-01"]);
    Ok(())
}

#[test]
fn nobody_moves_what_they_may_not_write() -> Res<()> {
    let team = team(12);
    // Theirs, of somebody else, and done, which the form locks.
    let (own, foreign, done) = (team.id(8), team.id(5), team.id(2));
    team.app.run(&Ctx::system(), |tx| {
        tx.write(TASK, &[done], vals! { "state" => "done" })
    })?;
    let before = [own, foreign, done].map(|id| team.days(id));
    for mode in ["gantt", "calendar"] {
        for (who, ids) in [
            (team.user, vec![own, foreign, done]),
            (team.guest, vec![own, foreign, done]),
            (team.lead, vec![foreign, done]),
            (team.other, vec![own, done]),
        ] {
            let mut browser = team.as_(who);
            browser.visit(&format!("list/team.task?view={mode}"))?;
            let can_move = who == team.lead || who == team.other;
            let shown = browser.component("main", mode).unwrap();
            assert_eq!(shown.get("canMove").is_some(), can_move);
            for id in ids {
                if can_move {
                    assert_eq!(
                        row(&browser, mode, id).get("locked"),
                        Some(&Json::Bool(true))
                    );
                }
                let [start, end] = team.days(id);
                let start = if mode == "gantt" { start.as_str() } else { "" };
                // A browser that offers what it was not given is refused all the same.
                let mut wily = team.as_(team.lead);
                wily.visit(&format!("list/team.task?view={mode}"))?;
                let event = wily.component("main", mode).unwrap();
                let here = event.path("/onMove/event").cloned().unwrap();
                let here = here.path("/context/here").unwrap().as_str().unwrap();
                let id = id.to_string();
                let context = Json::obj(vec![
                    ("here", Json::from(here)),
                    ("id", Json::from(id.as_str())),
                    ("fromStart", Json::from(start)),
                    ("fromEnd", Json::from(end.as_str())),
                    ("start", Json::from("")),
                    ("end", Json::from("2026-06-01")),
                ]);
                browser.act("days.move", context)?;
                assert!(!browser.notice().is_empty(), "{mode} {id}");
            }
        }
    }
    assert_eq!(before, [own, foreign, done].map(|id| team.days(id)));
    // And where nobody can, not even who may write.
    let mut browser = team.as_(team.lead);
    for mode in ["gantt", "calendar"] {
        browser.visit(&format!("list/team.still?view={mode}"))?;
        let shown = browser.component("main", mode).unwrap();
        assert!(shown.get("canMove").is_none() && shown.get("onMove").is_none());
    }
    Ok(())
}

#[test]
fn a_move_that_is_wrong_or_late_changes_nothing() -> Res<()> {
    let team = team(12);
    let id = team.id(8);
    let mut browser = team.as_(team.lead);
    browser.visit("list/team.task?view=gantt")?;
    let days = ["2026-01-09", "2026-01-14"];
    drag(
        &mut browser,
        "gantt",
        id,
        days,
        ["2026-01-15", "2026-01-14"],
    );
    assert!(browser.notice().contains("앞섭니다"));
    drag(&mut browser, "gantt", id, ["", "2026-01-14"], days);
    assert!(browser.notice().contains("다른 사람"));
    let text = id.to_string();
    for (key, value) in [("id", "x"), ("end", "2026-02-30"), ("end", "내일")] {
        let mut adds = vec![
            ("id", text.as_str()),
            ("fromStart", days[0]),
            ("fromEnd", days[1]),
            ("start", days[0]),
            ("end", days[1]),
        ];
        adds.retain(|(known, _)| *known != key);
        adds.push((key, value));
        browser.press("main", "gantt", "onMove", &adds)?;
        assert_eq!(browser.status, 400, "{key} {value}");
    }
    assert_eq!(team.days(id), days);
    // What the rules of the model refuse is said in their words.
    browser.visit("list/team.task?view=calendar")?;
    drag(
        &mut browser,
        "calendar",
        id,
        ["", "2026-01-14"],
        ["", "2026-01-01"],
    );
    assert!(browser.notice().contains("시작일보다"));
    assert_eq!(row(&browser, "calendar", id).str("day")?, "2026-01-14");
    Ok(())
}

#[test]
fn a_locked_record_stays_in_its_column() -> Res<()> {
    let team = team(6);
    let id = team.id(2);
    team.app.run(&Ctx::system(), |tx| {
        tx.write(TASK, &[id], vals! { "state" => "done" })
    })?;
    let mut browser = team.as_(team.lead);
    browser.visit("list/team.task?view=board")?;
    let id = id.to_string();
    let adds = [
        ("id", id.as_str()),
        ("from", "done"),
        ("to", "open"),
        ("after", ""),
    ];
    browser.press("main", "board", "onMove", &adds)?;
    assert!(browser.notice().contains("옮길 수 없습니다"));
    let done = browser.data("main", "/board/2/cards/0");
    assert_eq!(done.get("locked"), Some(&Json::Bool(true)));
    Ok(())
}

#[test]
fn a_thousand_are_all_there_and_more_than_two_say_so() -> Res<()> {
    let team = team(2_001);
    let mut browser = team.as_(team.lead);
    for mode in ["gantt", "calendar"] {
        let from = mbase::platform::now_millis();
        browser.visit(&format!("list/team.task?view={mode}"))?;
        println!("{mode}: {} ms", mbase::platform::now_millis() - from);
        let data = browser.data("main", &format!("/{mode}"));
        assert_eq!(data.arr("rows")?.len(), 2_000);
        assert!(text_at(&browser, "/note").contains("2001건 가운데 처음 2000건"));
    }
    Ok(())
}

#[test]
fn what_cannot_be_moved_is_told_at_the_start() {
    let extra = Module {
        models: |_| Ok(()),
        screens: |s| {
            s.list(
                ListView::new(TASK, "틀림")
                    .named("team.wrong")
                    .columns(&["name"])
                    .calendar(CalendarView::on("name").badges(&["nobody"]).can_move())
                    .gantt(GanttView::between("start", "due").sort("nothing")),
            );
        },
        admin: mui::no_screens,
    };
    let Err(Error::Bug(text)) = declare(&[TEAM, extra]) else {
        panic!("nobody has said anything");
    };
    for wanted in ["name은(는) 날짜 필드가", "nobody", "nothing"] {
        assert!(text.contains(wanted), "nobody misses {wanted}: {text}");
    }
}
