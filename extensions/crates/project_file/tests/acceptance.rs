use mbase::platform::now_millis;
use mbase::{Date, Dec, Error, Json, Res};
use mkernel::*;
use mpackage::declare::{self, Base};
use mpackage::pack;
use mprogram::standard;
use mui::App;
use mui::testing::{Browser, open_with, user};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const BUNDLE: &str = include_str!("../../../packages/project.madang");
const PROJECT: &str = "project.project";
const TASK: &str = "project.task";
const TIME: &str = "project.time";
const MILESTONE: &str = "project.milestone";
const JOB: &str = "job.job";
const ELEMENT: &str = "job.element";
const DEP: &str = "project.dependency";
const USER: &str = "project.user";
const WORKER: &str = "project.worker";
const OWNER: &str = "project.owner";

const UNFINISHED_PREREQUISITES: &str = "선행 작업이 남아 있으면 이를 기다리는 작업을 완료 상태로 둘 수 없습니다. 선행 작업을 완료하거나 취소하십시오. 선행 작업을 추가하거나 다시 열어야 한다면 이를 기다리는 작업을 먼저 진행 중으로 바꾸십시오.";
const UNFINISHED_CHILDREN: &str = "하위 작업이 남아 있으면 상위 작업을 완료 상태로 둘 수 없습니다. 하위 작업을 완료하거나 취소하십시오. 하위 작업을 추가하거나 다시 열어야 한다면 상위 작업을 먼저 진행 중으로 바꾸십시오.";
const UNFINISHED_MILESTONE_WORK: &str = "남은 작업이 연결된 마일스톤은 달성 상태로 둘 수 없습니다. 남은 작업을 완료하거나 취소하십시오. 작업을 추가하거나 다시 열어야 한다면 마일스톤을 먼저 예정으로 바꾸십시오.";
const POSITIVE_HOURS: &str = "'시간'은 0보다 커야 합니다.";
const SELF_PARENT: &str = "'상위 작업'으로 자기 자신을 고를 수 없습니다.";
const SELF_DEPENDENCY: &str = "'먼저 끝날 작업'으로 자기 자신을 고를 수 없습니다.";
const MUTUAL_PARENT: &str = "'상위 작업'과 서로의 하위 작업이 될 수 없습니다.";
const MUTUAL_DEPENDENCY: &str = "두 작업이 서로의 완료를 기다릴 수 없습니다.";

struct Fixture {
    app: App,
    ga: i64,
    na: i64,
    da: i64,
    ra: i64,
    ma: i64,
    customer: i64,
}

fn need<T>(value: Option<T>, what: &str) -> Res<T> {
    value.ok_or_else(|| Error::Bug(format!("시험 화면 또는 자료가 없습니다: {what}")))
}

fn fixture() -> Res<Fixture> {
    let names = standard::names_of(standard::MODULES)?;
    let base = Base {
        modules: standard::MODULES,
        names: &names,
    };
    let (registry, channels) = declare::load(&base, &[BUNDLE.to_string()]).map_err(|faults| {
        let lines: Vec<String> = faults.iter().map(|fault| fault.to_string()).collect();
        Error::Bug(lines.join("\n"))
    })?;
    let app = open_with(registry, channels, None)?;
    let ga = user(&app, "가", &[OWNER])?;
    let na = user(&app, "나", &[OWNER])?;
    let da = user(&app, "다", &[WORKER])?;
    let ra = user(&app, "라", &[WORKER])?;
    let ma = user(&app, "마", &[USER])?;
    let customer = app.run(&Ctx::system(), |tx| {
        tx.create(
            "res.partner",
            vals! { "name" => "시험 고객", "is_customer" => true },
        )
    })?;
    Ok(Fixture {
        app,
        ga,
        na,
        da,
        ra,
        ma,
        customer,
    })
}

fn form(page: &mut Browser<'_>, model: &str, id: i64) -> Res<()> {
    page.visit(&format!("form/{model}/{id}"))?;
    Ok(())
}

fn put(page: &mut Browser<'_>, fields: &[(&str, Json)]) {
    for (field, value) in fields {
        page.put("main", &format!("/draft/{field}"), value.clone());
    }
    page.put("main", "/ui/dirty", Json::Bool(true));
}

fn pick(id: i64, label: &str) -> Json {
    Json::obj(vec![
        ("id", Json::from(id.to_string().as_str())),
        ("label", Json::from(label)),
    ])
}

fn save(page: &mut Browser<'_>, fields: &[(&str, Json)]) -> Res<()> {
    put(page, fields);
    page.press("main", "save", "action", &[])?;
    Ok(())
}

fn new(page: &mut Browser<'_>, model: &str, fields: &[(&str, Json)]) -> Res<()> {
    page.visit(&format!("form/{model}/new"))?;
    save(page, fields)
}

fn edit(page: &mut Browser<'_>, model: &str, id: i64, fields: &[(&str, Json)]) -> Res<()> {
    form(page, model, id)?;
    page.press("main", "edit", "action", &[])?;
    save(page, fields)
}

fn action(page: &mut Browser<'_>, name: &str) -> Res<()> {
    page.press("main", &format!("run_{name}"), "action", &[])?;
    Ok(())
}

fn review(page: &mut Browser<'_>, name: &str, entries: &[(&str, Json)]) -> Res<()> {
    action(page, name)?;
    confirm(page, name, entries)
}

fn confirm(page: &mut Browser<'_>, name: &str, entries: &[(&str, Json)]) -> Res<()> {
    for (key, value) in entries {
        let input = need(
            page.components("dialog").iter().find_map(|item| {
                let path = item.path("/value/@path")?.as_str()?;
                path.split('/').find(|part: &&str| *part == *key)?;
                Some(path.to_string())
            }),
            key,
        )?;
        page.put("dialog", &input, value.clone());
    }
    page.press("dialog", &format!("run_{name}_confirm"), "action", &[])?;
    Ok(())
}

fn record(f: &Fixture, model: &str, name: &str) -> Res<i64> {
    f.app.run(&Ctx::system(), |tx| {
        let ids = tx.search(model, field("name").eq(name))?;
        match ids.as_slice() {
            [id] => Ok(*id),
            _ => Err(Error::Bug(format!("'{name}' 한 건이 필요합니다: {ids:?}"))),
        }
    })
}

fn make_project(f: &Fixture, page: &mut Browser<'_>, name: &str, private: bool) -> Res<i64> {
    new(
        page,
        PROJECT,
        &[
            ("name", Json::from(name)),
            ("customer_id", pick(f.customer, "시험 고객")),
            ("private", Json::Bool(private)),
        ],
    )?;
    record(f, PROJECT, name)
}

fn make_task(f: &Fixture, page: &mut Browser<'_>, project: i64, name: &str) -> Res<i64> {
    form(page, PROJECT, project)?;
    review(page, "add_task", &[("title", Json::from(name))])?;
    record(f, TASK, name)
}

fn assign(page: &mut Browser<'_>, task: i64, person: i64) -> Res<()> {
    form(page, TASK, task)?;
    review(page, "assign", &[("person", pick(person, "담당자"))])
}

fn make_time(f: &Fixture, page: &mut Browser<'_>, task: i64, hours: &str) -> Res<i64> {
    new(
        page,
        TIME,
        &[
            ("task_id", pick(task, "작업")),
            ("hours", Json::from(hours)),
        ],
    )?;
    let prefix = format!("form/{TIME}/");
    let id = page
        .location()
        .split_once(prefix.as_str())
        .and_then(|(_, id)| id.parse::<i64>().ok())
        .ok_or_else(|| {
            Error::Bug(format!(
                "시간 기록이 저장되지 않았습니다: {} / {}",
                page.notice(),
                page.data("main", "/errors")
            ))
        })?;
    f.app.run(&Ctx::system(), |tx| {
        assert_eq!(tx.link(TIME, id, "task_id")?, Some(task));
        Ok(id)
    })
}

fn make_milestone(f: &Fixture, page: &mut Browser<'_>, project: i64, name: &str) -> Res<i64> {
    new(
        page,
        MILESTONE,
        &[
            ("project_id", pick(project, "프로젝트")),
            ("name", Json::from(name)),
        ],
    )?;
    record(f, MILESTONE, name)
}

fn dump(f: &Fixture) -> Res<String> {
    f.app.run(&Ctx::system(), |tx| tx.dump())
}

fn rejected(f: &Fixture, before: &str, result: Res<()>, expected: &str) -> Res<()> {
    let reason = match result {
        Err(Error::Invalid(reason)) => reason,
        other => {
            return Err(Error::Bug(format!(
                "'{expected}' 거절이 필요합니다: {other:?}"
            )));
        }
    };
    assert_eq!(reason, expected);
    assert_eq!(dump(f)?, before);
    Ok(())
}

fn access_rejected(f: &Fixture, before: &str, result: Res<()>) -> Res<()> {
    match result {
        Err(Error::Access(reason)) => assert!(!reason.is_empty()),
        other => return Err(Error::Bug(format!("권한 거절이 필요합니다: {other:?}"))),
    }
    assert_eq!(dump(f)?, before);
    Ok(())
}

fn screen_rejected(f: &Fixture, before: &str, page: &Browser<'_>, expected: &str) -> Res<()> {
    let notice = page.data("main", "/notice");
    let errors = page.data("main", "/errors");
    let in_field = errors.as_obj().is_some_and(|fields| {
        fields
            .iter()
            .any(|(_, value)| value.as_str() == Some(expected))
    });
    let shell = page.data("shell", "/notice");
    let in_shell = shell.get("tone").and_then(|tone| tone.as_str()) == Some("bad")
        && shell.get("text").and_then(|text| text.as_str()) == Some(expected);
    assert!(
        notice.as_str() == Some(expected) || in_field || in_shell,
        "예상한 문구: {expected}, 화면: {notice} / {errors} / {shell}"
    );
    assert_eq!(dump(f)?, before);
    Ok(())
}

fn text(f: &Fixture, model: &str, id: i64, key: &str) -> Res<String> {
    f.app.run(&Ctx::system(), |tx| tx.text(model, id, key))
}

fn amount(f: &Fixture, model: &str, id: i64, key: &str, value: &str) -> Res<()> {
    f.app.run(&Ctx::system(), |tx| {
        assert_eq!(
            tx.dec(model, id, key)?,
            Dec::parse(value)?,
            "{model}.{key} ({id})"
        );
        Ok(())
    })
}

fn status(page: &mut Browser<'_>, task: i64, button: &str) -> Res<()> {
    form(page, TASK, task)?;
    action(page, button)
}

#[test]
fn case_01_project_task_and_filters() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "첫 프로젝트", false)?;
    let task = make_task(&f, &mut ga, project, "첫 작업")?;
    form(&mut ga, TASK, task)?;
    action(&mut ga, "assign")?;
    let source = need(
        ga.components("dialog").iter().find_map(|field| {
            let path = field.path("/value/@path")?.as_str()?;
            path.split('/').find(|part: &&str| *part == "person")?;
            Some(field.str("source").ok()?.to_string())
        }),
        "담당자 검색 출처",
    )?;
    let hits = picker(&mut ga, source.as_str(), "다")?;
    let assignee = need(
        hits.as_arr().and_then(|rows| {
            rows.iter().find(|hit| {
                hit.get("id")
                    .and_then(|id| id.as_str())
                    .and_then(|id| id.parse::<i64>().ok())
                    == Some(f.da)
                    && hit.get("label").and_then(|label| label.as_str()) == Some("다")
            })
        }),
        "검색 결과의 담당자 다",
    )?;
    confirm(&mut ga, "assign", &[("person", assignee.clone())])?;
    edit(
        &mut ga,
        TASK,
        task,
        &[
            ("due_date", Json::from("2026-12-23")),
            ("priority", Json::from("high")),
        ],
    )?;
    f.app.run(&Ctx::system(), |tx| {
        assert_eq!(tx.link(PROJECT, project, "owner_id")?, Some(f.ga));
        assert_eq!(tx.link(PROJECT, project, "customer_id")?, Some(f.customer));
        assert_eq!(tx.link(TASK, task, "assignee_id")?, Some(f.da));
        assert_eq!(tx.text(TASK, task, "priority")?, "high");
        assert_eq!(
            tx.date(TASK, task, "due_date")?
                .map(|day| day.to_string())
                .as_deref(),
            Some("2026-12-23")
        );
        Ok(())
    })?;
    let mut da = Browser::of(&f.app, f.da)?;
    status(&mut da, task, "start")?;
    assert_eq!(text(&f, TASK, task, "state")?, "running");
    for facet in ["remaining", "mine", "overdue"] {
        da.visit(&format!("list/{TASK}?facets={facet}"))?;
        assert!(
            da.data("main", "/rows").to_string().contains("첫 작업"),
            "{facet}: {}",
            da.data("main", "/rows")
        );
    }
    status(&mut da, task, "complete")?;
    assert_eq!(text(&f, TASK, task, "state")?, "done");
    for facet in ["remaining", "overdue"] {
        da.visit(&format!("list/{TASK}?facets={facet}"))?;
        assert!(!da.data("main", "/rows").to_string().contains("첫 작업"));
    }
    da.visit(&format!("list/{TASK}?facets=mine"))?;
    assert!(da.data("main", "/rows").to_string().contains("첫 작업"));
    Ok(())
}

#[test]
fn case_02_time_totals_edit_and_delete() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "시간 합계", false)?;
    let first = make_task(&f, &mut ga, project, "첫 시간 작업")?;
    let second = make_task(&f, &mut ga, project, "둘째 시간 작업")?;
    make_time(&f, &mut ga, first, "1.5")?;
    let edited = make_time(&f, &mut ga, first, "0.25")?;
    let deleted = make_time(&f, &mut ga, second, "2")?;
    amount(&f, TASK, first, "total_hours", "1.75")?;
    amount(&f, TASK, second, "total_hours", "2")?;
    amount(&f, PROJECT, project, "total_hours", "3.75")?;
    edit(&mut ga, TIME, edited, &[("hours", Json::from("0.5"))])?;
    amount(&f, TASK, first, "total_hours", "2")?;
    amount(&f, PROJECT, project, "total_hours", "4")?;
    form(&mut ga, TIME, deleted)?;
    let deletion = ga.components("main").iter().find_map(|item| {
        let label = item.get("label")?.as_str()?;
        if label == "삭제" {
            item.get("id")?.as_str().map(str::to_string)
        } else {
            None
        }
    });
    let deletion = need(
        deletion,
        &format!("시간 기록 삭제 {:?}", ga.components("main")),
    )?;
    ga.press("main", &deletion, "action", &[])?;
    amount(&f, TASK, second, "total_hours", "0")?;
    amount(&f, PROJECT, project, "total_hours", "2")
}

#[test]
fn case_02_zero_and_negative_hours_are_refused() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "시간 검증", false)?;
    let task = make_task(&f, &mut ga, project, "시간 입력 시험")?;
    for hours in ["0", "-0.25"] {
        let before = dump(&f)?;
        new(
            &mut ga,
            TIME,
            &[
                ("task_id", pick(task, "시간 입력 시험")),
                ("hours", Json::from(hours)),
            ],
        )?;
        screen_rejected(&f, &before, &ga, POSITIVE_HOURS)?;
    }
    Ok(())
}

#[test]
fn case_03_three_tasks_and_rounding() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "진행률", false)?;
    amount(&f, PROJECT, project, "progress", "0")?;
    let first = make_task(&f, &mut ga, project, "첫째")?;
    let second = make_task(&f, &mut ga, project, "둘째")?;
    let third = make_task(&f, &mut ga, project, "셋째")?;
    edit(&mut ga, TASK, second, &[("parent_id", pick(third, "셋째"))])?;
    status(&mut ga, first, "complete")?;
    amount(&f, PROJECT, project, "progress", "33")?;
    status(&mut ga, second, "complete")?;
    amount(&f, PROJECT, project, "progress", "67")?;
    status(&mut ga, third, "cancel")?;
    amount(&f, PROJECT, project, "progress", "100")
}

#[test]
fn case_03_half_rounds_up_and_all_cancelled_is_zero() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "반올림 확인", false)?;
    let mut tasks = Vec::new();
    for index in 1..=8 {
        tasks.push(make_task(
            &f,
            &mut ga,
            project,
            &format!("반올림 작업 {index}"),
        )?);
    }
    let first = need(tasks.first().copied(), "첫 번째 작업")?;
    status(&mut ga, first, "complete")?;
    amount(&f, PROJECT, project, "progress", "13")?;
    edit(&mut ga, TASK, first, &[("state", Json::from("planned"))])?;
    for task in tasks {
        status(&mut ga, task, "cancel")?;
    }
    amount(&f, PROJECT, project, "progress", "0")
}

#[test]
fn case_03_one_hundred_tasks_one_at_a_time() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "작업 백 건", false)?;
    let mut tasks = Vec::new();
    for index in 1..=100 {
        tasks.push(make_task(
            &f,
            &mut ga,
            project,
            &format!("작업 {index:03}"),
        )?);
    }
    for task in tasks.iter().take(40) {
        status(&mut ga, *task, "complete")?;
    }
    amount(&f, PROJECT, project, "progress", "40")?;
    for task in tasks.iter().skip(40).take(20) {
        status(&mut ga, *task, "cancel")?;
    }
    amount(&f, PROJECT, project, "progress", "50")?;
    for task in &tasks {
        make_time(&f, &mut ga, *task, "1.25")?;
    }
    amount(&f, PROJECT, project, "total_hours", "125")?;
    let response = ga.visit(&format!("form/{PROJECT}/{project}"))?;
    let screen = Json::Arr(response).to_string();
    assert!(
        screen.contains("진행률 (%)") && screen.contains("125"),
        "{screen}"
    );
    Ok(())
}

fn row(id: &str, field: &str, value: Json) -> Json {
    Json::obj(vec![
        ("id", Json::from(id)),
        ("kind", Json::from("item")),
        ("cells", Json::obj(vec![(field, value)])),
    ])
}

fn add_dependency(page: &mut Browser<'_>, task: i64, prerequisite: i64) -> Res<()> {
    form(page, TASK, task)?;
    page.press("main", "edit", "action", &[])?;
    let path = page.data("main", "/draft/dependency_ids");
    let mut dependencies = path.as_arr().unwrap_or(&[]).to_vec();
    dependencies.push(row("new_1", "before_id", pick(prerequisite, "선행 작업")));
    save(page, &[("dependency_ids", Json::Arr(dependencies))])
}

fn link_field(page: &mut Browser<'_>, model: &str, id: i64, field: &str, target: i64) -> Res<()> {
    edit(page, model, id, &[(field, pick(target, "연결할 문서"))])
}

fn direct_action(f: &Fixture, uid: i64, model: &str, id: i64, key: &str) -> Res<()> {
    f.app.run(&Ctx::user(uid), |tx| {
        tx.run_action(model, key, &[id], &Vals::new())?;
        Ok(())
    })
}

#[test]
fn case_04_two_prerequisites_and_late_attachment() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "선행 관계", false)?;
    let task = make_task(&f, &mut ga, project, "대기 작업")?;
    let first = make_task(&f, &mut ga, project, "첫 선행 작업")?;
    let second = make_task(&f, &mut ga, project, "둘째 선행 작업")?;
    let late = make_task(&f, &mut ga, project, "늦은 선행 작업")?;
    add_dependency(&mut ga, task, first)?;
    add_dependency(&mut ga, task, second)?;
    assert_eq!(
        f.app
            .run(&Ctx::system(), |tx| tx.links(TASK, task, "dependency_ids"))?
            .len(),
        2
    );
    status(&mut ga, first, "complete")?;
    let before = dump(&f)?;
    status(&mut ga, task, "complete")?;
    screen_rejected(&f, &before, &ga, UNFINISHED_PREREQUISITES)?;
    status(&mut ga, second, "complete")?;
    status(&mut ga, task, "complete")?;
    assert_eq!(text(&f, TASK, task, "state")?, "done");

    let before = dump(&f)?;
    add_dependency(&mut ga, task, late)?;
    screen_rejected(&f, &before, &ga, UNFINISHED_PREREQUISITES)?;
    edit(&mut ga, TASK, first, &[("state", Json::from("running"))])?;
    screen_rejected(&f, &before, &ga, UNFINISHED_PREREQUISITES)?;
    Ok(())
}

#[test]
fn case_04_open_children_cancelled_work_and_late_attachment() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "하위 작업", false)?;
    let parent = make_task(&f, &mut ga, project, "상위")?;
    let child = make_task(&f, &mut ga, project, "하위")?;
    let late = make_task(&f, &mut ga, project, "나중 하위")?;
    let prerequisite = make_task(&f, &mut ga, project, "취소할 선행 작업")?;
    link_field(&mut ga, TASK, child, "parent_id", parent)?;
    add_dependency(&mut ga, parent, prerequisite)?;
    status(&mut ga, prerequisite, "cancel")?;
    let before = dump(&f)?;
    status(&mut ga, parent, "complete")?;
    screen_rejected(&f, &before, &ga, UNFINISHED_CHILDREN)?;
    status(&mut ga, child, "cancel")?;
    status(&mut ga, parent, "complete")?;
    assert_eq!(text(&f, TASK, parent, "state")?, "done");

    let before = dump(&f)?;
    link_field(&mut ga, TASK, late, "parent_id", parent)?;
    screen_rejected(&f, &before, &ga, UNFINISHED_CHILDREN)?;
    edit(&mut ga, TASK, child, &[("state", Json::from("running"))])?;
    screen_rejected(&f, &before, &ga, UNFINISHED_CHILDREN)
}

#[test]
fn case_05_self_and_two_task_dependency_cycles() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "선행 순환", false)?;
    let a = make_task(&f, &mut ga, project, "작업 A")?;
    let b = make_task(&f, &mut ga, project, "작업 B")?;
    let before = dump(&f)?;
    add_dependency(&mut ga, a, a)?;
    screen_rejected(&f, &before, &ga, SELF_DEPENDENCY)?;
    add_dependency(&mut ga, a, b)?;
    assert_eq!(
        f.app
            .run(&Ctx::system(), |tx| tx.links(TASK, a, "dependency_ids"))?
            .len(),
        1
    );
    let before = dump(&f)?;
    add_dependency(&mut ga, b, a)?;
    screen_rejected(&f, &before, &ga, MUTUAL_DEPENDENCY)
}

#[test]
fn case_05_self_and_two_task_parent_cycles() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "상하 순환", false)?;
    let a = make_task(&f, &mut ga, project, "작업 A")?;
    let b = make_task(&f, &mut ga, project, "작업 B")?;
    let before = dump(&f)?;
    link_field(&mut ga, TASK, a, "parent_id", a)?;
    screen_rejected(&f, &before, &ga, SELF_PARENT)?;
    link_field(&mut ga, TASK, a, "parent_id", b)?;
    assert_eq!(
        f.app
            .run(&Ctx::system(), |tx| tx.link(TASK, a, "parent_id"))?,
        Some(b)
    );
    let before = dump(&f)?;
    link_field(&mut ga, TASK, b, "parent_id", a)?;
    screen_rejected(&f, &before, &ga, MUTUAL_PARENT)
}

#[test]
fn case_05_three_task_cycle_observation() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "세 작업 순환 관찰", false)?;
    let a = make_task(&f, &mut ga, project, "작업 A")?;
    let b = make_task(&f, &mut ga, project, "작업 B")?;
    let c = make_task(&f, &mut ga, project, "작업 C")?;
    for (task, prerequisite) in [(a, b), (b, c), (c, a)] {
        add_dependency(&mut ga, task, prerequisite)?;
    }
    f.app.run(&Ctx::system(), |tx| {
        for (task, prerequisite) in [(a, b), (b, c), (c, a)] {
            let ids = tx.search(
                DEP,
                field("task_id")
                    .eq(task)
                    .and(field("before_id").eq(prerequisite)),
            )?;
            assert_eq!(ids.len(), 1);
        }
        Ok(())
    })
}

#[test]
fn case_06_milestone_achievement_and_late_attachment() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "마일스톤 계획", false)?;
    let milestone = make_milestone(&f, &mut ga, project, "첫 납품")?;
    let a = make_task(&f, &mut ga, project, "검수")?;
    let b = make_task(&f, &mut ga, project, "납품")?;
    let late = make_task(&f, &mut ga, project, "나중 작업")?;
    for task in [a, b] {
        link_field(&mut ga, TASK, task, "milestone_id", milestone)?;
    }
    status(&mut ga, a, "complete")?;
    let before = dump(&f)?;
    form(&mut ga, MILESTONE, milestone)?;
    action(&mut ga, "achieve")?;
    screen_rejected(&f, &before, &ga, UNFINISHED_MILESTONE_WORK)?;
    status(&mut ga, b, "cancel")?;
    form(&mut ga, MILESTONE, milestone)?;
    action(&mut ga, "achieve")?;
    assert_eq!(text(&f, MILESTONE, milestone, "state")?, "achieved");
    let before = dump(&f)?;
    link_field(&mut ga, TASK, late, "milestone_id", milestone)?;
    screen_rejected(&f, &before, &ga, UNFINISHED_MILESTONE_WORK)?;
    edit(&mut ga, TASK, b, &[("state", Json::from("running"))])?;
    screen_rejected(&f, &before, &ga, UNFINISHED_MILESTONE_WORK)
}

fn write_rejected(f: &Fixture, model: &str, id: i64, vals: &Vals, why: &str) -> Res<()> {
    let before = dump(f)?;
    let result = f
        .app
        .run(&Ctx::user(f.ga), |tx| tx.write(model, &[id], vals.clone()));
    rejected(f, &before, result, why)?;
    let admin = f.app.run(&Ctx::system(), |tx| tx.xid("base.admin"))?;
    let result = f.app.run(&Ctx::admin(admin), |tx| {
        tx.sudo(|tx| tx.write(model, &[id], vals.clone()))
    });
    rejected(f, &before, result, why)
}

#[test]
fn case_07_completion_restrictions_apply_to_form_and_direct_writes() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "별도 저장 경로", false)?;
    let task = make_task(&f, &mut ga, project, "완료 대상")?;
    let parent = make_task(&f, &mut ga, project, "완료할 상위")?;
    let other = make_task(&f, &mut ga, project, "남은 작업")?;
    let child = make_task(&f, &mut ga, project, "남은 하위")?;
    add_dependency(&mut ga, task, other)?;
    link_field(&mut ga, TASK, child, "parent_id", parent)?;
    for (id, why) in [
        (task, UNFINISHED_PREREQUISITES),
        (parent, UNFINISHED_CHILDREN),
    ] {
        let before = dump(&f)?;
        edit(&mut ga, TASK, id, &[("state", Json::from("done"))])?;
        screen_rejected(&f, &before, &ga, why)?;
        write_rejected(&f, TASK, id, &vals! { "state" => "done" }, why)?;
    }
    status(&mut ga, other, "cancel")?;
    status(&mut ga, child, "complete")?;
    status(&mut ga, task, "complete")?;
    status(&mut ga, parent, "complete")?;
    write_rejected(
        &f,
        TASK,
        other,
        &vals! { "state" => "planned" },
        UNFINISHED_PREREQUISITES,
    )?;
    write_rejected(
        &f,
        TASK,
        child,
        &vals! { "state" => "planned" },
        UNFINISHED_CHILDREN,
    )?;
    let late = make_task(&f, &mut ga, project, "늦게 붙일 작업")?;
    write_rejected(
        &f,
        TASK,
        late,
        &vals! { "parent_id" => parent },
        UNFINISHED_CHILDREN,
    )?;
    write_rejected(
        &f,
        TASK,
        task,
        &vals! {
            "dependency_ids" => vec![Cmd::Create(vals!{ "before_id" => late })],
        },
        UNFINISHED_PREREQUISITES,
    )
}

#[test]
fn case_07_cycle_restrictions_apply_to_form_and_direct_writes() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "저장 경로 순환", false)?;
    let a = make_task(&f, &mut ga, project, "작업 A")?;
    let b = make_task(&f, &mut ga, project, "작업 B")?;
    write_rejected(&f, TASK, a, &vals! { "parent_id" => a }, SELF_PARENT)?;
    write_rejected(
        &f,
        TASK,
        a,
        &vals! {
            "dependency_ids" => vec![Cmd::Create(vals!{ "before_id" => a })],
        },
        SELF_DEPENDENCY,
    )?;
    link_field(&mut ga, TASK, a, "parent_id", b)?;
    add_dependency(&mut ga, a, b)?;
    write_rejected(&f, TASK, b, &vals! { "parent_id" => a }, MUTUAL_PARENT)?;
    write_rejected(
        &f,
        TASK,
        b,
        &vals! {
            "dependency_ids" => vec![Cmd::Create(vals!{ "before_id" => a })],
        },
        MUTUAL_DEPENDENCY,
    )
}

#[test]
fn case_07_milestone_restrictions_apply_to_form_and_direct_writes() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "마일스톤 저장", false)?;
    let milestone = make_milestone(&f, &mut ga, project, "검수일")?;
    let task = make_task(&f, &mut ga, project, "진행 중인 검수")?;
    let late = make_task(&f, &mut ga, project, "나중에 할 일")?;
    link_field(&mut ga, TASK, task, "milestone_id", milestone)?;
    let before = dump(&f)?;
    edit(
        &mut ga,
        MILESTONE,
        milestone,
        &[("state", Json::from("achieved"))],
    )?;
    screen_rejected(&f, &before, &ga, UNFINISHED_MILESTONE_WORK)?;
    write_rejected(
        &f,
        MILESTONE,
        milestone,
        &vals! { "state" => "achieved" },
        UNFINISHED_MILESTONE_WORK,
    )?;
    status(&mut ga, task, "complete")?;
    edit(
        &mut ga,
        MILESTONE,
        milestone,
        &[("state", Json::from("achieved"))],
    )?;
    assert_eq!(text(&f, MILESTONE, milestone, "state")?, "achieved");
    write_rejected(
        &f,
        TASK,
        late,
        &vals! { "milestone_id" => milestone },
        UNFINISHED_MILESTONE_WORK,
    )?;
    write_rejected(
        &f,
        TASK,
        task,
        &vals! { "state" => "running" },
        UNFINISHED_MILESTONE_WORK,
    )
}

#[test]
fn case_08_owners_assignees_and_public_readers() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let mut na = Browser::of(&f.app, f.na)?;
    let mut da = Browser::of(&f.app, f.da)?;
    let mut ma = Browser::of(&f.app, f.ma)?;
    let project = make_project(&f, &mut ga, "가의 공개 프로젝트", false)?;
    let other_project = make_project(&f, &mut na, "나의 공개 프로젝트", false)?;
    let task = make_task(&f, &mut ga, project, "다가 맡은 작업")?;
    let other_task = make_task(&f, &mut ga, project, "라가 맡은 작업")?;
    let na_task = make_task(&f, &mut na, other_project, "나의 프로젝트 작업")?;
    assign(&mut ga, task, f.da)?;
    assign(&mut ga, other_task, f.ra)?;
    edit(
        &mut ga,
        PROJECT,
        project,
        &[("name", Json::from("가가 고친 프로젝트"))],
    )?;
    edit(
        &mut ga,
        TASK,
        task,
        &[("name", Json::from("가가 고친 작업"))],
    )?;
    assert_eq!(text(&f, PROJECT, project, "name")?, "가가 고친 프로젝트");
    assert_eq!(text(&f, TASK, task, "name")?, "가가 고친 작업");
    status(&mut da, task, "start")?;
    assert_eq!(text(&f, TASK, task, "state")?, "running");
    status(&mut da, task, "complete")?;
    assert_eq!(text(&f, TASK, task, "state")?, "done");
    let time = make_time(&f, &mut da, task, "1.5")?;
    assert_eq!(
        f.app
            .run(&Ctx::system(), |tx| tx.link(TIME, time, "employee_id"))?,
        Some(f.da)
    );
    form(&mut ma, PROJECT, project)?;
    assert_eq!(ma.location(), format!("form/{PROJECT}/{project}"));
    assert!(ma.component("main", "edit").is_none());
    form(&mut ma, TASK, other_task)?;
    assert!(ma.component("main", "run_start").is_none());

    let before = dump(&f)?;
    let denied = f.app.run(&Ctx::user(f.ma), |tx| {
        tx.create(
            PROJECT,
            vals! { "name" => "직원이 만든 프로젝트", "customer_id" => f.customer },
        )?;
        Ok(())
    });
    access_rejected(&f, &before, denied)?;
    for (person, model, id, values) in [
        (
            f.ga,
            PROJECT,
            other_project,
            vals! { "name" => "다른 책임자의 프로젝트" },
        ),
        (
            f.ga,
            TASK,
            na_task,
            vals! { "name" => "다른 책임자의 작업" },
        ),
        (
            f.da,
            PROJECT,
            project,
            vals! { "name" => "담당자가 고친 프로젝트" },
        ),
        (f.da, TASK, task, vals! { "assignee_id" => f.ra }),
        (f.da, TASK, other_task, vals! { "state" => "running" }),
        (
            f.ma,
            PROJECT,
            project,
            vals! { "name" => "직원이 고친 프로젝트" },
        ),
        (f.ma, TIME, time, vals! { "hours" => 10 }),
    ] {
        let result = f
            .app
            .run(&Ctx::user(person), |tx| tx.write(model, &[id], values));
        access_rejected(&f, &before, result)?;
    }
    // Since 1.3.0 the buttons of a task are there only for who has a part in it, so that its card stays where it is.
    for (key, label) in [("start", "시작"), ("complete", "완료"), ("cancel", "취소")] {
        form(&mut da, TASK, other_task)?;
        assert!(da.component("main", &format!("run_{key}")).is_none());
        let why = format!("'라가 맡은 작업'은(는) 지금 상태에서 '{label}'을(를) 할 수 없습니다.");
        rejected(
            &f,
            &before,
            direct_action(&f, f.da, TASK, other_task, key),
            &why,
        )?;
    }
    access_rejected(&f, &before, direct_action(&f, f.da, TASK, task, "assign"))?;
    access_rejected(
        &f,
        &before,
        direct_action(&f, f.ma, TASK, other_task, "start"),
    )?;
    let result = f.app.run(&Ctx::user(f.da), |tx| {
        tx.create(TIME, vals! { "task_id" => other_task, "hours" => 1 })?;
        Ok(())
    });
    access_rejected(&f, &before, result)
}

struct Private {
    project: i64,
    task: i64,
    time: i64,
    milestone: i64,
}

fn make_private(f: &Fixture, page: &mut Browser<'_>) -> Res<Private> {
    let project = make_project(f, page, "비밀 기획안", true)?;
    let task = make_task(f, page, project, "비밀 초안 작업")?;
    let milestone = make_milestone(f, page, project, "비밀 검수일")?;
    link_field(page, TASK, task, "milestone_id", milestone)?;
    assign(page, task, f.da)?;
    let mut da = Browser::of(&f.app, f.da)?;
    let time = make_time(f, &mut da, task, "1.25")?;
    Ok(Private {
        project,
        task,
        time,
        milestone,
    })
}

fn command(page: &mut Browser<'_>, query: &str) -> Res<Json> {
    page.call(
        "commandSearch",
        Json::obj(vec![
            ("query", Json::from(query)),
            ("limit", Json::from(10)),
        ]),
    )
}

fn picker(page: &mut Browser<'_>, source: &str, query: &str) -> Res<Json> {
    page.call(
        "recordSearch",
        Json::obj(vec![
            ("source", Json::from(source)),
            ("query", Json::from(query)),
            ("limit", Json::from(10)),
        ]),
    )
}

fn visibility(f: &Fixture, page: &mut Browser<'_>, data: &Private, visible: bool) -> Res<()> {
    let time_name = text(f, TIME, data.time, "name")?;
    for (model, id, name) in [
        (PROJECT, data.project, "비밀 기획안"),
        (TASK, data.task, "비밀 초안 작업"),
        (TIME, data.time, time_name.as_str()),
        (MILESTONE, data.milestone, "비밀 검수일"),
    ] {
        page.visit(&format!("list/{model}"))?;
        assert_eq!(
            page.data("main", "/rows").to_string().contains(name),
            visible,
            "{model} 목록: {name}"
        );
        assert_eq!(
            command(page, name)?.to_string().contains(name),
            visible,
            "{model} 명령줄 검색: {name}"
        );
        let target = format!("form/{model}/{id}");
        let rendered = page.visit(&target)?;
        let rendered = Json::Arr(rendered).to_string();
        assert_eq!(
            rendered.contains(name),
            visible,
            "{model} 주소: {name}: {rendered}"
        );
        if !visible {
            assert!(
                !rendered.contains("/draft"),
                "{model} 비공개 주소의 응답: {rendered}"
            );
        }
    }
    Ok(())
}

#[test]
fn case_09_private_lists_search_addresses_and_participation_changes() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let mut na = Browser::of(&f.app, f.na)?;
    let mut da = Browser::of(&f.app, f.da)?;
    let mut ma = Browser::of(&f.app, f.ma)?;
    let private = make_private(&f, &mut ga)?;
    visibility(&f, &mut ga, &private, true)?;
    visibility(&f, &mut da, &private, true)?;
    visibility(&f, &mut na, &private, false)?;
    visibility(&f, &mut ma, &private, false)?;
    edit(
        &mut ga,
        PROJECT,
        private.project,
        &[("participant_first_id", pick(f.ma, "마"))],
    )?;
    visibility(&f, &mut ma, &private, true)?;
    edit(
        &mut ga,
        PROJECT,
        private.project,
        &[(
            "participant_first_id",
            Json::obj(vec![("id", Json::from("")), ("label", Json::from(""))]),
        )],
    )?;
    assert_eq!(
        f.app.run(&Ctx::system(), |tx| tx.link(
            PROJECT,
            private.project,
            "participant_first_id"
        ))?,
        None
    );
    visibility(&f, &mut ma, &private, false)?;
    assign(&mut ga, private.task, f.ra)?;
    assert_eq!(
        f.app.run(&Ctx::system(), |tx| tx.link(
            TASK,
            private.task,
            "assignee_id"
        ))?,
        Some(f.ra)
    );
    // Access from an assignment must end when there are no remaining assignments for that user.
    visibility(&f, &mut da, &private, false)?;
    let mut ra = Browser::of(&f.app, f.ra)?;
    visibility(&f, &mut ra, &private, true)
}

#[test]
fn case_09_private_records_are_absent_from_link_pickers() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let data = make_private(&f, &mut ga)?;
    let mut da = Browser::of(&f.app, f.da)?;
    da.visit(&format!("form/{TIME}/new"))?;
    let answers = picker(&mut da, "project.time/task_id", "비밀 초안 작업")?;
    assert!(answers.to_string().contains("비밀 초안 작업"), "{answers}");
    let mut na = Browser::of(&f.app, f.na)?;
    let open = make_project(&f, &mut na, "공개 작업장", false)?;
    let task = make_task(&f, &mut na, open, "공개 작업")?;
    form(&mut na, TASK, task)?;
    na.press("main", "edit", "action", &[])?;
    let answers = picker(&mut na, "project.task/parent_id", "비밀 초안 작업")?;
    assert!(!answers.to_string().contains("비밀 초안 작업"));
    let answers = picker(&mut na, "project.task/milestone_id", "비밀 검수일")?;
    assert!(!answers.to_string().contains("비밀 검수일"));
    na.visit(&format!("form/{MILESTONE}/new"))?;
    let answers = picker(&mut na, "project.milestone/project_id", "비밀 기획안")?;
    assert!(!answers.to_string().contains("비밀 기획안"));

    let mut ma = Browser::of(&f.app, f.ma)?;
    form(&mut ma, TASK, task)?;
    assert!(!ma.session().contains("비밀 초안 작업"));
    assert_ne!(data.task, task);
    Ok(())
}

/// The element of a project leads to tasks of private projects, so their names must not go along.
#[test]
fn case_09_private_link_labels_hide_names_even_with_known_ids() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let private = make_private(&f, &mut ga)?;
    let time_name = text(&f, TIME, private.time, "name")?;
    f.app.run(&Ctx::user(f.ma), |tx| {
        let mut disclosed = Vec::new();
        for (model, id, name) in [
            (PROJECT, private.project, "비밀 기획안"),
            (TASK, private.task, "비밀 초안 작업"),
            (TIME, private.time, time_name.as_str()),
            (MILESTONE, private.milestone, "비밀 검수일"),
        ] {
            match tx.name_of(model, id) {
                Ok(label) if label.contains(name) => disclosed.push(format!("{model} = {label}")),
                Ok(_) | Err(Error::Access(_) | Error::NotFound(_)) => (),
                Err(other) => return Err(other),
            }
        }
        assert!(
            disclosed.is_empty(),
            "연결 이름에 비공개 자료가 나왔습니다: {}",
            disclosed.join(", ")
        );
        Ok(())
    })
}

/// Goes through every link that a person can read, also outside this module. None leads to a document that is hidden from
/// that person, so no screen has such a name to show.
#[test]
fn case_09_no_readable_link_leads_to_a_hidden_document() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let hidden = make_private(&f, &mut ga)?;
    let open = make_project(&f, &mut ga, "가의 공개 일", false)?;
    let task = make_task(&f, &mut ga, open, "공개된 작업")?;
    assign(&mut ga, task, f.ra)?;
    let links = f.app.run(&Ctx::system(), |tx| {
        let mut links = Vec::new();
        for model in tx.registry().models() {
            for field in tx.registry().fields(&model.name)? {
                if let Kind::One { to } = &field.kind {
                    links.push((model.name.clone(), field.name.clone(), to.clone()));
                }
            }
        }
        Ok(links)
    })?;
    for person in [f.ma, f.na, f.ra] {
        let mut count = 0;
        f.app.run(&Ctx::user(person), |tx| {
            assert!(tx.read(TASK, &[hidden.task], &["name"]).is_err());
            for (model, key, to) in &links {
                let Ok(ids) = tx.search(model, field("id").gt(0)) else {
                    continue;
                };
                let Ok(rows) = tx.read(model, &ids, &[key]) else {
                    continue;
                };
                for value in rows.iter().flatten() {
                    if let Value::Ref(id) = value
                        && to.starts_with("project.")
                    {
                        count += 1;
                        assert!(tx.read(to, &[*id], &["id"]).is_ok(), "{model}.{key}: {id}");
                    }
                }
            }
            Ok(())
        })?;
        assert!(count > 0);
    }
    Ok(())
}

#[test]
fn project_bundle_matches_its_folder() -> Res<()> {
    let names = standard::names_of(standard::MODULES)?;
    let base = Base {
        modules: standard::MODULES,
        names: &names,
    };
    let folder = Path::new("../../packages/project");
    let scratch = Path::new("../../target/tmp");
    fs::create_dir_all(scratch)?;
    let output = scratch.join(format!("project-bundle-{}.madang", std::process::id()));
    pack::pack(&base, folder, &[], &output)?;
    let rebuilt = fs::read_to_string(&output);
    fs::remove_file(&output)?;
    assert!(
        rebuilt?.as_bytes() == BUNDLE.as_bytes(),
        "project 폴더의 내용이 바뀌었습니다. project.madang을 다시 묶으십시오."
    );
    Ok(())
}

/// A project of the kind that has a contract, with 가 in charge and 다 helping, and two pieces of work.
fn make_job(f: &Fixture, name: &str, chief: i64, members: Vec<i64>) -> Res<(i64, [i64; 2])> {
    f.app.run(&Ctx::system(), |tx| {
        let vals = vals! { "name" => name, "user_id" => chief, "member_ids" => members };
        let job = tx.create(JOB, vals)?;
        let mut own = [0; 2];
        for (place, name) in own.iter_mut().zip(["설계", "설치"]) {
            let vals = vals! { "name" => name, "job_id" => job, "way" => "tasks" };
            *place = tx.create(ELEMENT, vals)?;
        }
        Ok((job, own))
    })
}

fn join(f: &Fixture, person: i64, groups: &[&str]) -> Res<()> {
    f.app.run(&Ctx::system(), |tx| {
        for group in groups {
            let id = tx.find("res.groups", field("code").eq(*group))?;
            let add = vec![Cmd::Link(need(id, group)?)];
            tx.write("res.users", &[person], vals! { "group_ids" => add })?;
        }
        Ok(())
    })
}

fn readings(f: &Fixture, element: i64) -> Res<Vec<(String, String, Option<i64>)>> {
    f.app.run(&Ctx::system(), |tx| {
        let mut found = Vec::new();
        for id in tx.links(ELEMENT, element, "progress_ids")? {
            found.push((
                tx.dec("job.progress", id, "percent")?.to_string(),
                tx.text("job.progress", id, "what")?,
                tx.link("job.progress", id, "by_id")?,
            ));
        }
        Ok(found)
    })
}

/// What stage 5-1 asks for: what a team finishes is in the progress of the contract, by whichever way it was finished.
#[test]
fn case_10_a_finished_task_is_progress_of_the_contract() -> Res<()> {
    let f = fixture()?;
    join(&f, f.ga, &["job.owner"])?;
    let (job, [draw, fit]) = make_job(&f, "포장 설비", f.ga, vec![])?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let mut da = Browser::of(&f.app, f.da)?;
    let project = make_project(&f, &mut ga, "설비 만들기", false)?;
    edit(
        &mut ga,
        PROJECT,
        project,
        &[("job_id", pick(job, "포장 설비"))],
    )?;
    let mut tasks = Vec::new();
    for name in ["도면", "검토", "승인", "안내"] {
        form(&mut ga, PROJECT, project)?;
        let element = if name == "안내" { fit } else { draw };
        let entries = [
            ("title", Json::from(name)),
            ("element", pick(element, "수주 작업")),
        ];
        review(&mut ga, "add_task", &entries)?;
        let task = record(&f, TASK, name)?;
        assign(&mut ga, task, f.da)?;
        tasks.push(task);
    }
    assert_eq!(readings(&f, draw)?, []);
    // By the button, by the form, and by whoever writes the record without a screen.
    status(&mut da, tasks[0], "complete")?;
    let one = ("33.33".to_string(), "1 / 3건".to_string(), Some(f.da));
    assert_eq!(readings(&f, draw)?, [one]);
    edit(&mut ga, TASK, tasks[1], &[("state", Json::from("done"))])?;
    f.app.run(&Ctx::user(f.ga), |tx| {
        tx.set(TASK, tasks[2], "state", "cancelled")
    })?;
    let told = readings(&f, draw)?;
    assert_eq!(
        told[0],
        ("100".to_string(), "2 / 2건".to_string(), Some(f.ga))
    );
    assert_eq!(told.len(), 3);
    assert_eq!(readings(&f, fit)?, []);
    // The people of the contract see how many, and the page of the element opens.
    form(&mut ga, ELEMENT, draw)?;
    assert_eq!(
        ga.data("main", "/errors")
            .as_obj()
            .map(|it| it.len())
            .unwrap_or(0),
        0
    );
    Ok(())
}

/// Work inside the company has no contract, and nothing asks for one.
#[test]
fn case_10_work_inside_needs_no_contract() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "사무실 정리", false)?;
    let task = make_task(&f, &mut ga, project, "서랍 비우기")?;
    status(&mut ga, task, "complete")?;
    assert_eq!(text(&f, TASK, task, "state")?, "done");
    f.app.run(&Ctx::system(), |tx| {
        assert_eq!(tx.link(PROJECT, project, "job_id")?, None);
        assert_eq!(tx.link(TASK, task, "element_id")?, None);
        assert_eq!(tx.count("job.progress", Domain::All)?, 0);
        Ok(())
    })
}

/// Whoever has no part in a contract does not change its progress by joining tasks to it.
#[test]
fn case_10_only_who_has_a_part_joins() -> Res<()> {
    let f = fixture()?;
    for person in [f.ga, f.na] {
        join(&f, person, &["job.owner"])?;
    }
    let (job, [draw, _]) = make_job(&f, "나의 설비", f.na, vec![])?;
    let (other, [strange, _]) = make_job(&f, "가의 설비", f.ga, vec![])?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "가의 일", false)?;
    let task = make_task(&f, &mut ga, project, "끼어들기")?;
    let as_ga = |model: &str, id: i64, name: &str, to: i64| {
        f.app
            .run(&Ctx::user(f.ga), |tx| tx.set(model, id, name, to))
    };
    let words = |result: Res<()>| match result {
        Err(error) => error.user_message(),
        Ok(()) => String::new(),
    };
    let before = dump(&f)?;
    let said = words(as_ga(PROJECT, project, "job_id", job));
    // It doesn't say the name of what one may not see.
    assert!(
        said.contains("볼 권한이 없습니다") && !said.contains("나의 설비"),
        "{said}"
    );
    let said = words(as_ga(TASK, task, "element_id", draw));
    assert!(!said.is_empty() && !said.contains("설계"), "{said}");
    assert_eq!(dump(&f)?, before);
    // Who buys sees every contract, to choose one on an order. That is no part in it, by the button neither.
    join(&f, f.ga, &["purchase.user"])?;
    as_ga(PROJECT, project, "job_id", job)?;
    let said = words(as_ga(TASK, task, "element_id", draw));
    assert!(said.contains("일을 이을 수 없습니다"), "{said}");
    form(&mut ga, PROJECT, project)?;
    let entries = [
        ("title", Json::from("끼운 일")),
        ("element", pick(draw, "수주 작업")),
    ];
    let tried = review(&mut ga, "add_task", &entries);
    assert!(tried.is_err() || record(&f, TASK, "끼운 일").is_err());
    // Once he helps there, he may.
    f.app.run(&Ctx::system(), |tx| {
        tx.set(JOB, job, "member_ids", vec![f.ga])
    })?;
    as_ga(PROJECT, project, "job_id", job)?;
    assert!(!words(as_ga(TASK, task, "element_id", strange)).is_empty());
    as_ga(TASK, task, "element_id", draw)?;
    // The task would be left with work of another contract.
    let said = words(as_ga(PROJECT, project, "job_id", other));
    assert!(said.contains("'수주 작업'"), "{said}");
    Ok(())
}

/// The element says how many tasks there are, but not which, to those who may not see them.
#[test]
fn case_10_private_tasks_stay_private() -> Res<()> {
    let f = fixture()?;
    join(&f, f.ga, &["job.owner"])?;
    join(&f, f.ma, &["job.user"])?;
    let (job, [draw, _]) = make_job(&f, "포장 설비", f.ga, vec![f.ma])?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let private = make_private(&f, &mut ga)?;
    f.app.run(&Ctx::user(f.ga), |tx| {
        tx.set(PROJECT, private.project, "job_id", job)?;
        tx.set(TASK, private.task, "element_id", draw)
    })?;
    let mut ma = Browser::of(&f.app, f.ma)?;
    let page = Json::Arr(ma.visit(&format!("form/{ELEMENT}/{draw}"))?).to_string();
    assert!(page.contains("설계") && !page.contains("비밀"), "{page}");
    f.app.run(&Ctx::user(f.ma), |tx| {
        assert_eq!(tx.int(ELEMENT, draw, "project_task_ids_all")?, 1);
        assert!(tx.read(TASK, &[private.task], &["name"]).is_err());
        Ok(())
    })
}

/// The same tasks seen in the four ways: their ids, and the rows of each.
fn four(page: &mut Browser<'_>, conditions: &str) -> Res<[BTreeSet<i64>; 4]> {
    let ids = |rows: &[Json]| -> Res<BTreeSet<i64>> {
        let mut found = BTreeSet::new();
        for row in rows {
            let id = row
                .str("id")?
                .parse()
                .map_err(|_| Error::Bug("id".to_string()))?;
            assert!(found.insert(id), "한 작업이 두 번 보입니다.");
        }
        Ok(found)
    };
    page.visit(&format!("list/{TASK}?view=table{conditions}"))?;
    let table = ids(page.data("main", "/rows").as_arr().unwrap_or(&[]))?;
    page.visit(&format!("list/{TASK}?view=board{conditions}"))?;
    let mut cards = Vec::new();
    for column in page.data("main", "/board").as_arr().unwrap_or(&[]) {
        cards.extend(column.arr("cards")?.iter().cloned());
    }
    let board = ids(&cards)?;
    page.visit(&format!("list/{TASK}?view=gantt{conditions}"))?;
    let gantt = ids(page.data("main", "/gantt").arr("rows")?)?;
    page.visit(&format!("list/{TASK}?view=calendar{conditions}"))?;
    let calendar = ids(page.data("main", "/calendar").arr("rows")?)?;
    Ok([table, board, gantt, calendar])
}

struct Views {
    open: i64,
    /// Of the assignee 다, of the owner 가, and one in a private project of 나.
    tasks: [i64; 3],
}

fn plan(f: &Fixture) -> Res<Views> {
    let (mut ga, mut na) = (Browser::of(&f.app, f.ga)?, Browser::of(&f.app, f.na)?);
    let open = make_project(f, &mut ga, "공개 설비", false)?;
    let hidden = make_project(f, &mut na, "비공개 설비", true)?;
    let dated = make_task(f, &mut ga, open, "도면 그리기")?;
    assign(&mut ga, dated, f.da)?;
    let own = make_task(f, &mut ga, open, "자재 고르기")?;
    for name in ["날짜 없는 일", "취소한 일"] {
        make_task(f, &mut ga, open, name)?;
    }
    let secret = make_task(f, &mut na, hidden, "비밀 작업")?;
    f.app.run(&Ctx::system(), |tx| {
        let (from, until) = (Date::parse("2026-12-14")?, Date::parse("2026-12-18")?);
        tx.write(
            TASK,
            &[dated],
            vals! { "start_date" => from, "due_date" => until },
        )?;
        tx.write(TASK, &[own, secret], vals! { "due_date" => until })
    })?;
    let cancelled = record(f, TASK, "취소한 일")?;
    status(&mut ga, cancelled, "cancel")?;
    Ok(Views {
        open,
        tasks: [dated, own, secret],
    })
}

#[test]
fn case_11_four_views_show_the_same_tasks() -> Res<()> {
    let f = fixture()?;
    let views = plan(&f)?;
    let project = format!("&project_id={}", views.open);
    for (person, all) in [(f.ga, 4), (f.da, 4), (f.ma, 4), (f.na, 5)] {
        let mut page = Browser::of(&f.app, person)?;
        for (conditions, many) in [
            ("", all),
            ("&facets=remaining", all - 1),
            ("&facets=overdue", usize::MAX),
            ("&q=%EC%9D%BC", usize::MAX),
            (project.as_str(), usize::MAX),
        ] {
            let [table, board, gantt, calendar] = four(&mut page, conditions)?;
            if many != usize::MAX {
                assert_eq!(table.len(), many, "{conditions}");
            }
            assert!(!table.is_empty(), "{conditions}");
            assert_eq!(table, board, "보드 {conditions}");
            assert_eq!(table, gantt, "간트 {conditions}");
            assert_eq!(table, calendar, "달력 {conditions}");
            let [_, _, secret] = views.tasks;
            assert!(
                !table.contains(&secret) || person == f.na,
                "비공개 작업이 보입니다."
            );
            assert!(table.contains(&secret) || person != f.na || !conditions.is_empty());
        }
    }
    Ok(())
}

/// Sends a move as the browser of somebody who may, so that only the server is left to say no.
fn pull(f: &Fixture, sender: i64, person: i64, view: &str, context: &[(&str, &str)]) -> Res<()> {
    let mut lender = Browser::of(&f.app, sender)?;
    lender.visit(&format!("list/{TASK}?view={view}"))?;
    let shown = need(lender.component("main", view), view)?;
    let event = need(shown.path("/onMove/event"), "onMove")?.clone();
    let here = need(event.path("/context/here"), "here")?.clone();
    let mut all = vec![("here", here)];
    for (key, value) in context {
        all.push((*key, Json::from(*value)));
    }
    let mut page = Browser::of(&f.app, person)?;
    page.visit(&format!("list/{TASK}?view={view}"))?;
    page.act(event.str("name")?, Json::obj(all))?;
    assert!(!page.notice().is_empty() || page.status != 200, "{view}");
    Ok(())
}

#[test]
fn case_11_nobody_drags_what_is_not_theirs() -> Res<()> {
    let f = fixture()?;
    let views = plan(&f)?;
    let [dated, own, secret] = views.tasks;
    let before = dump(&f)?;
    // Who has no part, another owner, and for the days also who only works on it.
    for (person, id, is_state) in [
        (f.ma, dated, true),
        (f.ra, dated, true),
        (f.na, dated, true),
        (f.da, own, true),
        (f.ga, secret, true),
        (f.ma, dated, false),
        (f.da, dated, false),
        (f.na, dated, false),
        (f.ga, secret, false),
    ] {
        let text = id.to_string();
        if is_state {
            let context = [
                ("id", text.as_str()),
                ("from", "planned"),
                ("to", "running"),
                ("after", ""),
            ];
            pull(&f, f.ga, person, "board", &context)?;
        } else {
            let start = text_or(&f, id, "start_date")?;
            for (view, from, to) in [
                ("gantt", start.as_str(), "2026-12-15"),
                ("calendar", "", ""),
            ] {
                let context = [
                    ("id", text.as_str()),
                    ("fromStart", from),
                    ("fromEnd", "2026-12-18"),
                    ("start", to),
                    ("end", "2026-12-19"),
                ];
                pull(&f, f.ga, person, view, &context)?;
            }
        }
        assert_eq!(dump(&f)?, before, "{person} {id}");
    }
    // They are not offered it either.
    for (person, view) in [
        (f.ma, "gantt"),
        (f.ma, "calendar"),
        (f.ma, "board"),
        (f.da, "calendar"),
    ] {
        let mut page = Browser::of(&f.app, person)?;
        page.visit(&format!("list/{TASK}?view={view}"))?;
        let data = match view {
            "board" => page.data("main", "/board/0/cards"),
            _ => page.data("main", &format!("/{view}/rows")),
        };
        let can_move =
            need(page.component("main", view), view)?.get("canMove") == Some(&Json::Bool(true));
        for row in data.as_arr().unwrap_or(&[]) {
            assert!(!can_move || row.get("locked") == Some(&Json::Bool(true)));
        }
    }
    Ok(())
}

#[test]
fn case_11_who_has_a_part_drags() -> Res<()> {
    let f = fixture()?;
    let [dated, _, _] = plan(&f)?.tasks;
    let id = dated.to_string();
    let mut da = Browser::of(&f.app, f.da)?;
    da.visit(&format!("list/{TASK}?view=board"))?;
    let adds = [
        ("id", id.as_str()),
        ("from", "planned"),
        ("to", "running"),
        ("after", ""),
    ];
    da.press("main", "board", "onMove", &adds)?;
    assert_eq!(text_or(&f, dated, "state")?, "running");
    let mut ga = Browser::of(&f.app, f.ga)?;
    ga.visit(&format!("list/{TASK}?view=gantt"))?;
    let days = |from: [&'static str; 2], to: [&'static str; 2]| {
        vec![
            ("fromStart", from[0]),
            ("fromEnd", from[1]),
            ("start", to[0]),
            ("end", to[1]),
        ]
    };
    let mut adds = days(["2026-12-14", "2026-12-18"], ["2026-12-16", "2026-12-20"]);
    adds.push(("id", id.as_str()));
    ga.press("main", "gantt", "onMove", &adds)?;
    assert_eq!(text_or(&f, dated, "start_date")?, "2026-12-16");
    ga.visit(&format!("list/{TASK}?view=calendar"))?;
    let mut adds = days(["", "2026-12-20"], ["", "2026-12-15"]);
    adds.push(("id", id.as_str()));
    ga.press("main", "calendar", "onMove", &adds)?;
    assert!(ga.notice().contains("시작일보다 앞설 수 없습니다"));
    assert_eq!(text_or(&f, dated, "due_date")?, "2026-12-20");
    Ok(())
}

/// What stands in a field as text, empty for nothing.
fn text_or(f: &Fixture, task: i64, key: &str) -> Res<String> {
    f.app.run(&Ctx::system(), |tx| {
        Ok(match key {
            "state" => tx.text(TASK, task, key)?,
            _ => tx
                .date(TASK, task, key)?
                .map(|day| day.to_string())
                .unwrap_or_default(),
        })
    })
}

const RULE: &str = "project.automation";

fn automate(f: &Fixture, by: i64, project: i64, vals: Vals) -> Res<i64> {
    f.app.run(&Ctx::user(by), |tx| {
        tx.create(RULE, vals.set("scope_id", project))
    })
}

fn todos(f: &Fixture, who: i64) -> Res<Vec<String>> {
    f.app.run(&Ctx::user(who), |tx| {
        let all = tx.own_activities()?.into_iter();
        Ok(all.map(|it| it.what).collect())
    })
}

/// The names of the automations that somebody has heard of.
fn heard(f: &Fixture, who: i64) -> Res<Vec<String>> {
    f.app.run(&Ctx::user(who), |tx| {
        let all = tx.own_news()?.into_iter();
        Ok(all
            .filter_map(|it| match it.what {
                Told::Rule(name) => Some(name),
                _ => None,
            })
            .collect())
    })
}

/// Who did it and what the rules said, in the history of a task.
fn ruled(f: &Fixture, task: i64) -> Res<Vec<(String, String)>> {
    f.app.run(&Ctx::system(), |tx| {
        let all = tx.history(TASK, task)?.into_iter();
        Ok(all
            .filter(|it| it.kind == "rule")
            .map(|it| (it.user, it.body))
            .collect())
    })
}

/// Answers a question of a form on which others depend, and lets the form follow.
fn choose(page: &mut Browser<'_>, key: &str, value: &str) -> Res<()> {
    put(page, &[(key, Json::from(value))]);
    let bound = format!("/draft/{key}");
    let input = page.components("main").iter().find_map(|it| {
        let path = it.path("/value/@path")?.as_str()?;
        (path == bound).then(|| it.str("id").map(str::to_string))
    });
    page.press("main", &need(input, key)??, "onChange", &[])?;
    Ok(())
}

/// What stage 5-3 asks for, by the screens: 가 writes the rules, 다 works, and both hear of it once.
#[test]
fn case_12_rules_tell_and_give_to_do() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let mut da = Browser::of(&f.app, f.da)?;
    let project = make_project(&f, &mut ga, "설비 만들기", false)?;
    let task = make_task(&f, &mut ga, project, "도면")?;
    new(
        &mut ga,
        RULE,
        &[
            ("name", Json::from("끝나면 책임자에게")),
            ("scope_id", pick(project, "설비 만들기")),
            ("when_state", Json::from("done")),
            ("to_project_id_owner_id", Json::Bool(true)),
        ],
    )?;
    ga.visit(&format!("form/{RULE}/new"))?;
    choose(&mut ga, "cause", "assignee_id")?;
    choose(&mut ga, "does", "todo")?;
    save(
        &mut ga,
        &[
            ("name", Json::from("맡으면 계획부터")),
            ("scope_id", pick(project, "설비 만들기")),
            ("to_assignee_id", Json::Bool(true)),
            ("what", Json::from("일정 적기")),
            ("days", Json::from("2")),
        ],
    )?;
    assert_eq!(
        f.app
            .run(&Ctx::system(), |tx| tx.count(RULE, Domain::All))?,
        2
    );
    assign(&mut ga, task, f.da)?;
    assert_eq!(todos(&f, f.da)?, ["일정 적기"]);
    status(&mut da, task, "start")?;
    assert_eq!(heard(&f, f.ga)?, Vec::<String>::new());
    status(&mut da, task, "complete")?;
    assert_eq!(heard(&f, f.ga)?, ["끝나면 책임자에게"]);
    assert_eq!(heard(&f, f.da)?, Vec::<String>::new());
    let all = ruled(&f, task)?;
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all.contains(&(
        "다".to_string(),
        "끝나면 책임자에게\n가에게 알림".to_string()
    )));
    assert!(all.contains(&(
        "가".to_string(),
        "맡으면 계획부터\n다에게 할 일 맡김: 일정 적기".to_string()
    )));
    // Only who is in charge writes them, and only who sees the project reads them.
    let vals = || vals! { "name" => "몰래", "when_state" => "done", "to_followers" => true };
    for who in [f.na, f.da, f.ma] {
        assert!(matches!(
            automate(&f, who, project, vals()),
            Err(Error::Access(_))
        ));
    }
    let other = make_project(&f, &mut ga, "비밀 기획안", true)?;
    automate(&f, f.ga, other, vals())?;
    for (who, wanted) in [(f.ga, 3), (f.da, 2), (f.ma, 2)] {
        let seen = f
            .app
            .run(&Ctx::user(who), |tx| tx.count(RULE, Domain::All))?;
        assert_eq!(seen, wanted);
    }
    Ok(())
}

/// Of a private project, and however somebody is meant: as a person, as a follower, or as who had it before.
#[test]
fn case_12_nobody_hears_of_what_they_can_not_see() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "비밀 기획안", true)?;
    let task = make_task(&f, &mut ga, project, "비밀 초안")?;
    let mut rules = Vec::new();
    for who in [f.na, f.ra, f.ma] {
        for does in ["tell", "todo"] {
            for (cause, state) in [
                ("state", Value::from("running")),
                ("assignee_id", Value::Null),
            ] {
                let vals = vals! {
                    "name" => "새는지 봄", "cause" => cause, "when_state" => state, "does" => does,
                    "person_id" => who, "what" => "비밀 일", "to_followers" => true,
                };
                rules.push(automate(&f, f.ga, project, vals)?);
            }
        }
    }
    // 라 follows while it is theirs, and then it isn't any more.
    assign(&mut ga, task, f.ra)?;
    f.app
        .run(&Ctx::user(f.ra), |tx| tx.follow_record(TASK, task, true))?;
    assign(&mut ga, task, f.da)?;
    let reached = |f: &Fixture| {
        f.app.run(&Ctx::system(), |tx| {
            let mut found = Vec::new();
            for who in [f.na, f.ra, f.ma] {
                // Followers get a line for the change itself, which they can't read.
                let told = tx.search("mail.log", field("kind").eq("rule"))?;
                let told: Vec<Value> = told.into_iter().map(Value::Int).collect();
                let own = field("user_id").eq(who);
                let of_rules = own.clone().and(field("source").is_in(told));
                found.push(tx.count("mail.news", of_rules)?);
                found.push(tx.count("mail.activity", own)?);
            }
            Ok(found)
        })
    };
    // 라 has what came while it was theirs.
    let before = reached(&f)?;
    assert_eq!((before[0], before[1], before[4], before[5]), (0, 0, 0, 0));
    status(&mut ga, task, "start")?;
    assert_eq!(reached(&f)?, before);
    assert_eq!(text(&f, TASK, task, "state")?, "running");
    for rule in rules {
        assert!(text(&f, RULE, rule, "problem")?.contains("보내지 않았습니다"));
    }
    for who in [f.na, f.ra, f.ma] {
        assert_eq!(heard(&f, who)?, Vec::<String>::new());
        assert_eq!(todos(&f, who)?, Vec::<String>::new());
    }
    // Who has made the rules finds how many of them are in trouble beside the menu.
    ga.visit("home")?;
    let all = format!("{:?}", ga.data("shell", ""));
    let wanted = r#"Str("list/project.automation")), ("count", Int(12))"#;
    assert!(all.contains(wanted), "{all}");
    Ok(())
}

/// A contract with money and progress comes to the same, whether its rules are switched on or off.
#[test]
fn case_12_rules_change_neither_money_nor_documents() -> Res<()> {
    let mut all = Vec::new();
    for is_on in [false, true] {
        let f = fixture()?;
        join(&f, f.ga, &["job.owner"])?;
        let (job, [draw, _]) = make_job(&f, "포장 설비", f.ga, vec![])?;
        let mut ga = Browser::of(&f.app, f.ga)?;
        let mut da = Browser::of(&f.app, f.da)?;
        let project = make_project(&f, &mut ga, "설비 만들기", false)?;
        let joined = [("job_id", pick(job, "포장 설비"))];
        edit(&mut ga, PROJECT, project, &joined)?;
        for (cause, state) in [
            ("state", Value::from("done")),
            ("state", Value::from("running")),
            ("assignee_id", Value::Null),
        ] {
            for does in ["tell", "todo"] {
                let vals = vals! {
                    "name" => "모두에게", "cause" => cause, "when_state" => state.clone(),
                    "does" => does, "what" => "보기", "to_assignee_id" => true,
                    "to_project_id_owner_id" => true, "to_followers" => true,
                    "person_id" => f.ma, "is_on" => is_on,
                };
                automate(&f, f.ga, project, vals)?;
            }
        }
        let task = make_task(&f, &mut ga, project, "도면")?;
        link_field(&mut ga, TASK, task, "element_id", draw)?;
        assign(&mut ga, task, f.da)?;
        status(&mut da, task, "start")?;
        status(&mut da, task, "complete")?;
        assert_eq!(readings(&f, draw)?.len(), 1);
        assert_eq!(ruled(&f, task)?.is_empty(), !is_on);
        let text = dump(&f)?;
        let of = |it: &&str| {
            let quiet = ["mail.", RULE, "ui.", "res.users "];
            !quiet.iter().any(|start| it.starts_with(start)) && !it.contains("mui.form_key")
        };
        // The second value is the number of the commit, and to have seen some news is a commit too.
        let plain = |it: &str| match it.splitn(3, ", ").collect::<Vec<_>>().as_slice() {
            [head, _, rest] => format!("{head}, {rest}"),
            _ => it.to_string(),
        };
        let lines: Vec<String> = text.lines().filter(of).map(plain).collect();
        all.push(lines);
    }
    let [plain, ruled] = all.as_slice() else {
        return Err(Error::Bug("두 번이 필요합니다.".to_string()));
    };
    assert_eq!(plain.len(), ruled.len());
    for (one, other) in plain.iter().zip(ruled) {
        assert_eq!(one, other);
    }
    Ok(())
}

const EXTRA: &str = "ir.extra";

/// What the administrator adds to the tasks of a company.
fn add_extra(f: &Fixture, company: i64, name: &str, kind: &str) -> Res<i64> {
    f.app.run(&Ctx::system(), |tx| {
        let mut vals = vals! {
            "name" => name, "model" => TASK, "kind" => kind, "company_id" => company,
        };
        if kind == "choice" {
            let all = ["입고 검사", "출하 검사"].into_iter();
            let all: Vec<Cmd> = all
                .map(|name| Cmd::Create(vals! { "name" => name }))
                .collect();
            vals = vals.set("option_ids", all);
        }
        tx.create(EXTRA, vals)
    })
}

fn option(f: &Fixture, extra: i64, place: usize) -> Res<i64> {
    let all = f
        .app
        .run(&Ctx::system(), |tx| tx.links(EXTRA, extra, "option_ids"))?;
    need(all.get(place).copied(), "선택지")
}

fn fill_extra(f: &Fixture, person: i64, task: i64, extra: i64, value: Value) -> Res<()> {
    f.app.run(&Ctx::user(person), |tx| {
        tx.set_extras(TASK, task, vec![(extra, value)])
    })
}

/// Everything but the definitions, their values and what was said about them.
fn business(f: &Fixture) -> Res<Vec<String>> {
    let text = dump(f)?;
    let of = |it: &&str| {
        let quiet = ["ir.extra", "mail.", "ui."];
        !quiet.iter().any(|start| it.starts_with(start)) && !it.contains("mui.form_key")
    };
    // The second value is the number of the commit: a task counts as written when a value of it is.
    let plain = |it: &str| match it.splitn(3, ", ").collect::<Vec<_>>().as_slice() {
        [head, _, rest] => format!("{head}, {rest}"),
        _ => it.to_string(),
    };
    Ok(text.lines().filter(of).map(plain).collect())
}

/// What stage 5-4 asks for: the whole invented company with its orders, budgets, claims and books stays as it is.
#[test]
fn case_13_what_a_company_adds_changes_no_money() -> Res<()> {
    let f = fixture()?;
    f.app.run(&Ctx::system(), standard::load_demo)?;
    join(&f, f.ga, &["job.owner"])?;
    let (job, [draw, _]) = make_job(&f, "포장 설비", f.ga, vec![])?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "설비 만들기", false)?;
    edit(
        &mut ga,
        PROJECT,
        project,
        &[("job_id", pick(job, "포장 설비"))],
    )?;
    let task = make_task(&f, &mut ga, project, "도면")?;
    link_field(&mut ga, TASK, task, "element_id", draw)?;
    status(&mut ga, task, "complete")?;
    let company = f.app.run(&Ctx::system(), |tx| tx.xid("base.company"))?;
    let before = business(&f)?;
    assert!(before.len() > 500, "{}", before.len());
    let same = |what: &str| -> Res<()> {
        let now = business(&f)?;
        assert_eq!(now.len(), before.len(), "{what}");
        for (one, other) in before.iter().zip(&now) {
            assert_eq!(one, other, "{what}");
        }
        Ok(())
    };
    let sum = add_extra(&f, company, "견적 금액", "number")?;
    let check = add_extra(&f, company, "검사 구분", "choice")?;
    same("더함")?;
    fill_extra(
        &f,
        f.ga,
        task,
        sum,
        Value::Dec(Dec::parse("999999999.123456")?),
    )?;
    fill_extra(&f, f.ga, task, check, Value::Ref(option(&f, check, 0)?))?;
    same("적음")?;
    let all = [sum, check];
    f.app
        .run(&Ctx::system(), |tx| tx.set(EXTRA, sum, "name", "다른 이름"))?;
    same("이름을 바꿈")?;
    let root = user(&f.app, "관리", &["base.system"])?;
    let press = |action: &str, args: Vals| {
        f.app.run(&Ctx::at(Channel::Admin, root), |tx| {
            for id in all {
                tx.run_action(EXTRA, action, &[id], &args)?;
            }
            Ok(())
        })
    };
    // The new account is no work of theirs.
    let before = business(&f)?;
    let same = |what: &str| -> Res<()> {
        assert!(business(&f)? == before, "{what}");
        Ok(())
    };
    press("hide", vals! {})?;
    same("숨김")?;
    press("show", vals! {})?;
    same("되살림")?;
    press("hide", vals! {})?;
    press("erase", vals! { "count" => 1 })?;
    same("지움")?;
    let left = |model: &str| f.app.run(&Ctx::system(), |tx| tx.count(model, Domain::All));
    assert_eq!([left(EXTRA)?, left("ir.extra.value")?], [0, 0]);
    Ok(())
}

/// The name and the value of one company are nowhere for somebody of another: no screen, no search, no error.
#[test]
fn case_13_another_company_learns_nothing() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "우리 일", false)?;
    let task = make_task(&f, &mut ga, project, "도면")?;
    let company = f.app.run(&Ctx::system(), |tx| tx.xid("base.company"))?;
    let extra = add_extra(&f, company, "비밀장비번호", "text")?;
    let check = add_extra(&f, company, "비밀검사구분", "choice")?;
    fill_extra(&f, f.ga, task, extra, Value::from("ZX-4711"))?;
    fill_extra(&f, f.ga, task, check, Value::Ref(option(&f, check, 0)?))?;
    let other = f.app.run(&Ctx::system(), |tx| {
        let other = tx.create("res.company", vals! { "name" => "다른 회사" })?;
        let vals = vals! { "company_ids" => Value::Refs(vec![other]), "company_id" => other };
        tx.write("res.users", &[f.na], vals)?;
        Ok(other)
    })?;
    let mut na = Browser::of(&f.app, f.na)?;
    let own = make_project(&f, &mut na, "저쪽 일", false)?;
    let theirs = make_task(&f, &mut na, own, "저쪽 도면")?;
    // One of theirs with a value, so that the list of both is not only empty.
    let of_other = add_extra(&f, other, "저쪽 항목", "text")?;
    fill_extra(&f, f.na, theirs, of_other, Value::from("N-1"))?;
    let mut seen = String::new();
    let mut look = |page: &Browser<'_>| {
        for path in ["", "/rows", "/facets", "/errors", "/notice", "/draft"] {
            seen.push_str(&page.data("main", path).to_string());
        }
        seen.push_str(&format!("{:?}", page.components("main")));
        seen.push_str(&page.notice());
    };
    let option = option(&f, check, 0)?;
    for place in [
        format!("list/{TASK}?view=table"),
        format!("list/{TASK}?view=table&facets=extra.{extra}:filled"),
        format!("list/{TASK}?view=table&facets=extra.{check}:{option}"),
        format!("list/{TASK}?view=table&group=extra.{check}"),
        format!("list/{TASK}?view=board&group=extra.{check}"),
        format!("list/{TASK}?view=gantt"),
        format!("list/{TASK}?view=calendar"),
        format!("form/{TASK}/{task}"),
        format!("form/{TASK}/{theirs}"),
        "list/ir.extra".to_string(),
        format!("form/ir.extra/{extra}"),
        "home".to_string(),
    ] {
        na.visit(&place)?;
        look(&na);
        na.visit("home")?;
    }
    na.visit(&format!("list/{TASK}?view=table&q=ZX-4711"))?;
    assert_eq!(na.data("main", "/count"), Json::from(0_i64));
    for query in ["ZX-4711", "비밀장비번호"] {
        let found = command(&mut na, query)?.to_string();
        // Nothing but what was asked comes back.
        assert!(!found.contains("도면"), "{found}");
    }
    // By hand, with the number of the other company's.
    form(&mut na, TASK, theirs)?;
    na.press("main", "edit", "action", &[])?;
    na.put("main", &format!("/draft/extra.{extra}"), Json::from("x"));
    na.press("main", "save", "action", &[])?;
    look(&na);
    for id in [extra, 999_999] {
        let refused = fill_extra(&f, f.na, theirs, id, Value::from("x"));
        seen.push_str(&need(refused.err(), "거절")?.user_message());
    }
    for word in ["비밀장비번호", "비밀검사구분", "ZX-4711", "입고 검사"] {
        assert!(!seen.contains(word), "{word}");
    }
    assert!(seen.contains("저쪽 항목") && seen.contains("N-1"));
    Ok(())
}

/// Who may change the task may change these, by the form and by the board, and nobody else.
#[test]
fn case_13_the_board_goes_by_what_was_added() -> Res<()> {
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    let project = make_project(&f, &mut ga, "우리 일", false)?;
    let task = make_task(&f, &mut ga, project, "도면")?;
    let company = f.app.run(&Ctx::system(), |tx| tx.xid("base.company"))?;
    let check = add_extra(&f, company, "검사 구분", "choice")?;
    let (first, second) = (option(&f, check, 0)?, option(&f, check, 1)?);
    let board = format!("list/{TASK}?view=board&group=extra.{check}");
    let columns = |page: &Browser<'_>| -> Vec<(String, usize)> {
        let all = page.data("main", "/board");
        let all = all.as_arr().unwrap_or(&[]).iter();
        all.map(|it| {
            let cards = it.arr("cards").map(|cards| cards.len()).unwrap_or(0);
            (it.str("label").unwrap_or("").to_string(), cards)
        })
        .collect()
    };
    let of = |counts: [usize; 3]| -> Vec<(String, usize)> {
        let names = ["없음", "입고 검사", "출하 검사"].into_iter();
        names.map(str::to_string).zip(counts).collect()
    };
    ga.visit(&board)?;
    assert_eq!(columns(&ga), of([1, 0, 0]));
    let id = task.to_string();
    let first = first.to_string();
    let moved = [
        ("id", id.as_str()),
        ("from", ""),
        ("to", first.as_str()),
        ("after", ""),
    ];
    // 마 only reads, and sends what the browser of 가 would.
    let before = dump(&f)?;
    let event = need(ga.component("main", "board"), "board")?;
    let event = need(event.path("/onMove/event"), "onMove")?.clone();
    let mut all = Vec::new();
    for (key, value) in need(event.get("context").and_then(|it| it.as_obj()), "context")? {
        let bound = value.get("@path").and_then(|it| it.as_str());
        let value = bound.map_or(value.clone(), |path| ga.data("main", path));
        all.push((key.as_str(), value));
    }
    all.extend(moved.iter().map(|(key, value)| (*key, Json::from(*value))));
    let mut ma = Browser::of(&f.app, f.ma)?;
    ma.visit(&board)?;
    ma.act(event.str("name")?, Json::obj(all))?;
    assert!(ma.notice().contains("옮길 수 없습니다"), "{}", ma.notice());
    assert_eq!(dump(&f)?, before);
    ga.press("main", "board", "onMove", &moved)?;
    assert_eq!(columns(&ga), of([0, 1, 0]), "{}", ga.notice());
    // The same once more comes from a board that is out of date.
    ga.press("main", "board", "onMove", &moved)?;
    assert_eq!(columns(&ga), of([0, 1, 0]));
    let key = format!("extra.{check}");
    edit(
        &mut ga,
        TASK,
        task,
        &[(key.as_str(), Json::from(second.to_string()))],
    )?;
    ga.visit(&board)?;
    assert_eq!(columns(&ga), of([0, 0, 1]));
    ga.visit(&format!("list/{TASK}?view=table&group=extra.{check}"))?;
    let groups = ga.data("main", "/groups").to_string();
    assert!(groups.contains("출하 검사"), "{groups}");
    assert!(!groups.contains("입고 검사"), "{groups}");
    Ok(())
}

/// How long it takes with as many as a company may add on ten thousand tasks. It prints the times and is only of use in
/// a release build: `cargo test --release -p project_file --test acceptance -- --ignored --nocapture ten_thousand`.
#[test]
#[ignore]
fn ten_thousand_tasks_with_all_that_may_be_added() -> Res<()> {
    const TASKS: usize = 10_000;
    let f = fixture()?;
    let mut ga = Browser::of(&f.app, f.ga)?;
    // A project has room for 32 parts of 32 tasks.
    let mut projects = Vec::new();
    for place in 0..13 {
        projects.push(make_project(&f, &mut ga, &format!("큰 일 {place}"), false)?);
    }
    let company = f.app.run(&Ctx::system(), |tx| tx.xid("base.company"))?;
    let mut tasks = Vec::new();
    for part in 0..TASKS.div_ceil(25) {
        let project = projects[part / 32];
        tasks.extend(f.app.run(&Ctx::system(), |tx| {
            let mut made = Vec::new();
            let mut bucket = 0;
            for place in 0..25 {
                if place == 0 {
                    bucket = tx.create("project.bucket", vals! { "project_id" => project })?;
                }
                let vals = vals! {
                    "name" => format!("작업 {part}-{place}"), "project_id" => project,
                    "bucket_id" => bucket, "assignee_id" => f.ga,
                };
                made.push(tx.create(TASK, vals)?);
            }
            Ok(made)
        })?);
    }
    let took = |what: &str, page: &mut Browser<'_>, place: &str| -> Res<()> {
        page.visit("home")?;
        let begun = now_millis();
        page.visit(place)?;
        let count = page.data("main", "/count").to_string();
        println!(
            "{what}: {} ms, {count}건",
            now_millis().saturating_sub(begun)
        );
        Ok(())
    };
    let table = format!("list/{TASK}?view=table");
    took("더하기 전 목록", &mut ga, &table)?;
    let mut extras = Vec::new();
    for place in 0..20 {
        let kind = ["choice", "text", "number", "date"][place % 4];
        extras.push(add_extra(&f, company, &format!("항목 {place}"), kind)?);
    }
    let options = [option(&f, extras[0], 0)?, option(&f, extras[0], 1)?];
    let begun = now_millis();
    for (part, tasks) in tasks.chunks(25).enumerate() {
        f.app.run(&Ctx::user(f.ga), |tx| {
            let all = tx.extras(TASK)?;
            for (place, task) in tasks.iter().enumerate() {
                let mut values = Vec::new();
                for extra in &all {
                    let value = match &extra.kind {
                        ExtraKind::Choice(options) => Value::Ref(options[place % 2].0),
                        ExtraKind::Number => Value::Dec(Dec::from_int(i64::from(extra.id > 0))?),
                        ExtraKind::Date => Value::Date(tx.today()),
                        ExtraKind::Text => Value::from(format!("EQ-{part}-{place}")),
                    };
                    values.push((extra.id, value));
                }
                tx.set_extras(TASK, *task, values)?;
            }
            Ok(())
        })?;
    }
    println!("값 20만 건 적기: {} ms", now_millis().saturating_sub(begun));
    let first = extras[0];
    took("목록(열 20개)", &mut ga, &table)?;
    for (what, place) in [
        (
            "프로젝트(관련 문서 줄)",
            format!("form/{PROJECT}/{}", projects[0]),
        ),
        ("작업(관련 문서 줄)", format!("form/{TASK}/{}", tasks[0])),
    ] {
        took(what, &mut ga, &place)?;
        println!("  {}", ga.data("main", "/related"));
    }
    for (what, more) in [
        (
            "고르기 하나로 거름",
            format!("&facets=extra.{first}:{}", options[0]),
        ),
        ("없음으로 거름", format!("&facets=extra.{first}:empty")),
        (
            "세 항목으로 거름",
            format!(
                "&facets=extra.{first}:{},extra.{}:filled,extra.{}:filled",
                options[0], extras[1], extras[2]
            ),
        ),
        ("낱말로 찾음", "&q=EQ-7-7".to_string()),
        ("묶음", format!("&group=extra.{first}")),
    ] {
        took(what, &mut ga, &format!("{table}{more}"))?;
    }
    took(
        "보드",
        &mut ga,
        &format!("list/{TASK}?view=board&group=extra.{first}"),
    )?;
    let begun = now_millis();
    fill_extra(&f, f.ga, tasks[0], first, Value::Ref(options[1]))?;
    println!("값 하나 고치기: {} ms", now_millis().saturating_sub(begun));
    Ok(())
}
