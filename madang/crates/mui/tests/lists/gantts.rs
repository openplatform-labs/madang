//! Schedules: which line says what, and to whom.

use crate::demo::text_at;
use mbase::{Error, Json, Res};
use mkernel::*;
use mui::testing::{Browser, open, user};
use mui::*;

const TASK: &str = "plan.task";

fn models(b: &mut Builder) -> Res<()> {
    b.group("plan.user", "일정", &[]);
    b.group("plan.boss", "일정 관리", &["plan.user"]);
    b.model(TASK, "일")
        .field("name", text("이름").required())
        .field("place", text("곳"))
        .field("starts", date("시작"))
        .field("ends", date("끝"))
        .field("level", integer("깊이").default(1))
        .field("percent", decimal("진척").digits(1))
        .field("is_sum", boolean("묶음"))
        .field("fixed", date("정한 날").groups(&["plan.boss"]))
        .field("is_late", boolean("늦음"))
        .field("wait_ids", one2many("앞의 일", "plan.wait", "after_id"))
        .order("place, id")
        .permit("plan.user", "crud", Domain::All)
        .done()?;
    b.model("plan.wait", "기다림")
        .field("after_id", many2one("뒤", TASK).required())
        .field("before_id", many2one("앞", TASK).required())
        .permit("plan.user", "crud", Domain::All)
        .done()
}

fn gantt() -> GanttView {
    GanttView::between("starts", "ends")
        .title("name")
        .group("place")
        .level("level")
        .percent("percent")
        .sum("is_sum")
        .fixed("fixed")
        .badges(&["is_late"])
        .after("wait_ids", "before_id")
}

fn screens(s: &mut Screens) {
    s.stage("plan", "일정", StageIcon::Sale);
    s.list(
        ListView::new(TASK, "일정")
            .stage("plan")
            .columns(&["name", "starts", "ends"])
            .facet(Facet::new("late", "늦음", field("is_late").eq(true)))
            .mark(Tone::Bad, field("is_late").eq(true))
            .gantt(gantt())
            .opens_as(Mode::Gantt)
            .empty("일이 없습니다."),
    );
    s.form(FormView::new(TASK));
}

const PLAN: Module = Module {
    models,
    screens,
    admin: mui::no_screens,
};

fn day(text: &str) -> mbase::Date {
    mbase::Date::parse(text).unwrap()
}

fn fill(tx: &mut Tx) -> Res<Vec<i64>> {
    let first = tx.create(
        TASK,
        vals! {
            "name" => "설계", "place" => "가", "starts" => day("2026-01-10"),
            "ends" => day("2026-01-12"), "percent" => 40, "is_late" => true,
            "fixed" => day("2026-01-10"),
        },
    )?;
    let whole = vals! {
        "name" => "제작", "place" => "가", "starts" => day("2026-01-13"),
        "ends" => day("2026-01-20"), "is_sum" => true,
    };
    let whole = tx.create(TASK, whole)?;
    let below = vals! {
        "name" => "용접", "place" => "가", "starts" => day("2026-01-13"),
        "ends" => day("2026-01-13"), "level" => 2,
    };
    let below = tx.create(TASK, below)?;
    let undated = tx.create(
        TASK,
        vals! { "name" => "경비", "place" => "나", "starts" => day("2030-01-01"), "fixed" => day("2030-01-01") },
    )?;
    tx.create(
        "plan.wait",
        vals! { "after_id" => below, "before_id" => first },
    )?;
    tx.create(
        "plan.wait",
        vals! { "after_id" => undated, "before_id" => below },
    )?;
    Ok(vec![first, whole, below, undated])
}

fn rows(browser: &Browser) -> Vec<Json> {
    let data = browser.data("main", "/gantt");
    data.arr("rows").unwrap().to_vec()
}

#[test]
fn a_line_says_its_days_in_numbers_and_words() -> Res<()> {
    let app = open(&[PLAN])?;
    let ids = app.run(&Ctx::system(), fill)?;
    let boss = user(&app, "boss", &["plan.boss"])?;
    let clerk = user(&app, "clerk", &["plan.user"])?;
    let mut boss = Browser::of(&app, boss)?;
    boss.visit("list/plan.task")?;
    let found = rows(&boss);
    assert_eq!(found.len(), 4);
    let first = &found[0];
    assert_eq!(first.str("label")?, "설계");
    assert_eq!(first.str("group")?, "가");
    assert_eq!(first.str("start")?, "2026-01-10");
    assert_eq!(first.str("end")?, "2026-01-12");
    assert_eq!(first.str("badge")?, "늦음");
    assert_eq!(first.str("tone")?, "bad");
    assert_eq!(first.str("text")?, "2026-01-10 ~ 2026-01-12 · 3일 · 40%");
    assert_eq!(first.path("/fixed"), Some(&Json::Bool(true)));
    assert_eq!(found[1].path("/sum"), Some(&Json::Bool(true)));
    assert_eq!(
        found[2].path("/after/0").unwrap().as_str().unwrap(),
        ids[0].to_string()
    );
    assert!(found[2].path("/depth").is_some());
    // Half a period is none, and a day that was chosen for nothing says nothing.
    assert!(found[3].path("/start").is_none());
    assert!(found[3].path("/fixed").is_none());
    assert_eq!(found[3].str("text")?, "날짜 없음 · 0%");
    let data = boss.data("main", "/gantt");
    assert_eq!(data.str("from")?, "2026-01-10");
    assert_eq!(data.str("until")?, data.str("today")?);
    boss.save(env!("CARGO_TARGET_TMPDIR"), "gantt")?;
    // Who may not see the day that was chosen isn't told that there is one.
    let mut clerk = Browser::of(&app, clerk)?;
    clerk.visit("list/plan.task")?;
    assert!(rows(&clerk).iter().all(|row| row.path("/fixed").is_none()));
    // A line whose predecessor isn't on the screen doesn't name it.
    clerk.visit("list/plan.task?facets=late")?;
    assert_eq!(rows(&clerk).len(), 1);
    let id = ids[0].to_string();
    clerk.press("main", "gantt", "onOpen", &[("id", id.as_str())])?;
    assert_eq!(
        clerk.location(),
        format!("form/plan.task/{id}?from=plan.task")
    );
    clerk.visit("list/plan.task?view=table")?;
    assert!(clerk.component("main", "table").is_some());
    Ok(())
}

#[test]
fn an_empty_schedule_says_so_and_a_long_one_is_cut() -> Res<()> {
    let app = open(&[PLAN])?;
    let clerk = user(&app, "clerk", &["plan.user"])?;
    let mut clerk = Browser::of(&app, clerk)?;
    clerk.visit("list/plan.task")?;
    assert!(rows(&clerk).is_empty());
    assert_eq!(text_at(&clerk, "/empty"), "일이 없습니다.");
    app.run(&Ctx::system(), |tx| {
        for number in 0..301 {
            tx.create(TASK, vals! { "name" => format!("일 {number}") })?;
        }
        Ok(())
    })?;
    clerk.visit("list/plan.task")?;
    assert_eq!(rows(&clerk).len(), 300);
    assert!(text_at(&clerk, "/note").contains("처음 300개만"));
    Ok(())
}

fn wrong(s: &mut Screens) {
    let gantt = GanttView::between("name", "ends")
        .level("percent")
        .percent("name")
        .sum("starts")
        .fixed("name")
        .badges(&["level"])
        .after("wait_ids", "nobody");
    s.list(
        ListView::new(TASK, "일정 2")
            .named("plan.wrong")
            .columns(&["name"])
            .gantt(gantt),
    );
    s.list(
        ListView::new(TASK, "일정 3")
            .named("plan.none")
            .columns(&["name"])
            .opens_as(Mode::Gantt),
    );
}

#[test]
fn what_is_no_day_is_told_at_the_start() {
    let extra = Module {
        models: |_| Ok(()),
        screens: wrong,
        admin: mui::no_screens,
    };
    let Err(Error::Bug(text)) = declare(&[PLAN, extra]) else {
        panic!("nobody has said anything");
    };
    for wanted in [
        "plan.wrong: name은(는) 날짜 필드가",
        "plan.wrong: percent은(는) 정수",
        "plan.wrong: name은(는) 숫자",
        "plan.wrong: starts은(는) 예/아니오",
        "plan.wrong: name은(는) 날짜나 예/아니오",
        "plan.wrong: level은(는) 예/아니오",
        "nobody",
        "plan.none: gantt을(를) 선언하지",
    ] {
        assert!(text.contains(wanted), "nobody misses {wanted}: {text}");
    }
}
