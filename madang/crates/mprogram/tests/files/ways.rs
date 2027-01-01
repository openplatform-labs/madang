//! A list of a module that comes as a file, seen as a board, a schedule and a calendar.

use crate::common::{faults, load};
use mbase::{Json, Res};
use mkernel::*;
use mpackage::declare::{self, Base};
use mprogram::standard;
use mui::testing::{Browser, open_with, user};
use mui::{App, Mode, Moves};

const WORKS: &str = r#"module works "일감"
  maker sample
  version 1.0.0
  language 1
  platform 1
  summary "일감을 여러 가지로 봅니다."
  needs app_base
  reads res.users: name

group works.user "일감" includes base.user

model works.work "일감"
  field name text "이름" required
  field owner_id link res.users "책임자" on_delete refuse
  field start date "시작일"
  field due date "마감일"
  field urgent yesno "급함"
  field room choice "방" default "small"
    small "작은 방"
    large "큰 방"
  field state choice "상태" readonly default "open"
    open "남음"
    busy "하는 중"
    done "끝남"
  allow works.user read
  allow works.user create, write where owner_id == me

menu crm works "일감"

list works.work "일감" in works
  columns name, owner_id, start, due, state
  filter urgent "급한 것" where urgent == yes
  group state, owner_id, due:month
  board state (busy: start, done: finish)
  card owner_id, state, urgent, due
  gantt start to due by owner_id
  calendar due

form works.work
  section main "일감": name, owner_id, start, due, urgent, room

button start on works.work "시작" for works.user where state == "open" and owner_id == me
  do
    set this.state = "busy"

button finish on works.work "끝" for works.user where state == "busy" and owner_id == me
  do
    set this.state = "done"

about
  {"version":"1.0","createSurface":{"surfaceId":"about","catalogId":"urn:madang:catalog:1","components":[
    {"id":"root","component":"Column","children":["intro"]},
    {"id":"intro","component":"Text","text":"일감을 봅니다."}
  ]}}
"#;
const WORK: &str = "works.work";

fn shop(text: &str) -> (App, i64, i64, Vec<i64>) {
    let (registry, views) = load(&[text]).unwrap();
    let app = open_with(registry, views, None).unwrap();
    let own = user(&app, "own", &["works.user"]).unwrap();
    let other = user(&app, "other", &["works.user"]).unwrap();
    let ids = app
        .run(&Ctx::system(), |tx| {
            let mut ids = Vec::new();
            for (name, owner, due) in [("가", own, 9), ("나", other, 9), ("다", own, 0)] {
                let day = mbase::Date::parse("2026-01-01")?.add_days(due)?;
                let vals = vals! { "name" => name, "owner_id" => owner };
                let vals = if due > 0 { vals.set("due", day) } else { vals };
                ids.push(tx.create(WORK, vals)?);
            }
            Ok(ids)
        })
        .unwrap();
    (app, own, other, ids)
}

fn row(rows: &[Json], id: i64) -> &Json {
    let id = id.to_string();
    rows.iter()
        .find(|row| row.str("id").unwrap() == id)
        .unwrap()
}

#[test]
fn a_file_has_four_ways_to_see_a_list() -> Res<()> {
    let (app, own, _, ids) = shop(WORKS);
    let mut browser = Browser::of(&app, own)?;
    browser.visit("list/works.work")?;
    let views = browser.component("main", "filter").unwrap();
    assert_eq!(
        views.get("views").unwrap().to_string(),
        r#"["table","board","gantt","calendar"]"#
    );
    browser.visit("list/works.work?view=board")?;
    let cards = browser.data("main", "/board/0/cards");
    let cards = cards.as_arr().unwrap();
    assert_eq!(cards.len(), 3);
    // The column says the state already, and the card of somebody else stays where it is.
    let first = row(cards, ids[0]);
    assert!(!first.get("badges").unwrap().to_string().contains("남음"));
    assert!(first.get("locked").is_none());
    assert!(row(cards, ids[1]).get("locked").is_some());
    let card = ids[0].to_string();
    let adds = [
        ("id", card.as_str()),
        ("from", "open"),
        ("to", "busy"),
        ("after", ""),
    ];
    browser.press("main", "board", "onMove", &adds)?;
    assert_eq!(browser.data("main", "/board/1/cards/0").str("id")?, card);

    browser.visit("list/works.work?view=calendar")?;
    let calendar = browser.data("main", "/calendar");
    let first = row(calendar.arr("rows")?, ids[0]);
    assert!(first.get("badges").unwrap().to_string().contains("하는 중"));
    let adds = [
        ("id", card.as_str()),
        ("fromStart", ""),
        ("fromEnd", "2026-01-10"),
        ("start", ""),
        ("end", "2026-01-12"),
    ];
    browser.press("main", "calendar", "onMove", &adds)?;
    browser.visit("list/works.work?view=gantt")?;
    let gantt = browser.data("main", "/gantt");
    let first = row(gantt.arr("rows")?, ids[0]);
    assert_eq!(first.str("end")?, "2026-01-12");
    assert!(first.str("note")?.contains("하는 중"));
    assert!(!first.str("group")?.is_empty());
    assert_eq!(gantt.arr("rows")?.len(), 3);
    Ok(())
}

/// A module that rests is only read, and its buttons are gone.
#[test]
fn a_module_that_rests_moves_nothing() {
    let names = standard::names_of(standard::MODULES).unwrap();
    let base = Base {
        modules: standard::MODULES,
        names: &names,
    };
    let mut packages = declare::read_all(&[WORKS.to_string()]).unwrap();
    packages[0].is_off = true;
    let (_, views) = declare::declare(&base, &packages).unwrap();
    let view = views.office.list(WORK).unwrap();
    assert!(view.modes().contains(&Mode::Calendar));
    assert_eq!(view.board.as_ref().unwrap().moves, Moves::Never);
    assert!(!view.gantt.as_ref().unwrap().can_move);
    assert!(!view.calendar.as_ref().unwrap().can_move);
}

#[test]
fn a_board_without_buttons_writes_the_field() -> Res<()> {
    let text = WORKS.replace("board state (busy: start, done: finish)", "board room");
    let (app, own, _, ids) = shop(&text);
    let mut browser = Browser::of(&app, own)?;
    browser.visit("list/works.work?view=board")?;
    let card = ids[0].to_string();
    let adds = [
        ("id", card.as_str()),
        ("from", "small"),
        ("to", "large"),
        ("after", ""),
    ];
    browser.press("main", "board", "onMove", &adds)?;
    assert_eq!(browser.data("main", "/board/1/cards/0").str("id")?, card);
    Ok(())
}

#[test]
fn what_can_not_be_seen_so_does_not_start() {
    assert_eq!(faults(&[WORKS]), "");
    for (old, new, wanted) in [
        (
            "gantt start to due",
            "gantt name to due",
            "name: 날짜가 아닙니다",
        ),
        ("gantt start to due", "gantt start until due", "to"),
        (
            "gantt start to due by owner_id",
            "gantt start to due by due",
            "due: 날짜는",
        ),
        ("calendar due", "calendar room", "room: 날짜가 아닙니다"),
        ("calendar due", "calendar due\n  calendar start", "한 번만"),
        ("calendar due", "calendar nothing", "nothing"),
        (
            "board state (busy: start, done: finish)",
            "board name",
            "choice나 link",
        ),
        ("(busy: start,", "(gone: start,", "gone"),
        ("(busy: start,", "(busy: leave,", "leave: 없는 버튼"),
        ("(busy: start,", "(busy start,", ":"),
        ("due:month", "due", "due: 날짜는 due:month처럼"),
        ("due:month", "due:moon", "due:moon"),
        ("group state", "group state:month", "state:month"),
        ("card owner_id", "card nobody", "nobody"),
        (
            "  board state (busy: start, done: finish)\n  card owner_id, state, urgent, due\n  gantt start to due by owner_id\n  calendar due\n",
            "  card owner_id\n",
            "card는 board",
        ),
    ] {
        assert_eq!(WORKS.matches(old).count(), 1, "{old}");
        let found = faults(&[&WORKS.replace(old, new)]);
        assert!(found.contains(wanted), "{new}: {found}");
    }
}
