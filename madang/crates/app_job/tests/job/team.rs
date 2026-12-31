//! Progress that follows from the tasks of a team. The module that has them is made up here: `app_job` knows none.

use crate::setup::*;
use app_job::progress::{self, MODEL, Said};
use app_job::{OWNER, USER};
use mbase::{Clock, DateTime, Res};
use mkernel::*;
use mui::Module;

const TASK: &str = "team.task";

const TEAM: Module = Module {
    models: team,
    screens: mui::no_screens,
    admin: mui::no_screens,
};

fn team(b: &mut Builder) -> Res<()> {
    b.model(TASK, "작업")
        .field("name", text("이름"))
        .field("is_done", boolean("끝남"))
        .field("element_id", many2one("수주 작업", ELEMENT))
        .permit("base.user", "crud", Domain::All)
        .done()?;
    b.extend(ELEMENT)
        .field("team_ids", one2many("팀의 작업", TASK, "element_id"))
        .field("team_done", integer("끝남").stored())
        .field("team_all", integer("모두").stored())
        .compute(&["team_done", "team_all"], count, &["team_ids.is_done"])
        .done()?;
    let tally = Tally {
        done: "team_done".to_string(),
        all: "team_all".to_string(),
    };
    b.tally(ELEMENT, tally)
}

fn count(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = field("element_id").eq(*id);
        let all = tx.count(TASK, own.clone())?;
        let done = tx.count(TASK, own.and(field("is_done").eq(true)))?;
        tx.assign(ELEMENT, *id, "team_done", done)?;
        tx.assign(ELEMENT, *id, "team_all", all)?;
    }
    Ok(())
}

struct Site {
    chief: Ctx,
    member: Ctx,
    /// Has nothing to do with the project.
    helper: Ctx,
    helper_id: i64,
    job: i64,
    element: i64,
    tasks: Vec<i64>,
}

fn site() -> Res<(Db, Site)> {
    let mut modules = MODULES.to_vec();
    modules.push(TEAM);
    let registry = mui::declare_models(&modules, |_: &mut Builder| Ok(()))?;
    let mut db = Db::for_tests(registry, Clock::fixed(DateTime::from_secs(1_798_070_400)?))?;
    let site = step(&mut db, |tx| {
        let mut person = |login: &str, group: &str| {
            let group = tx.find("res.groups", field("code").eq(group))?.unwrap();
            let vals = vals! {
                "name" => login, "login" => login, "password" => "x", "group_ids" => vec![group],
            };
            tx.create("res.users", vals)
        };
        let (chief, member) = (person("chief", OWNER)?, person("member", USER)?);
        let helper = person("helper", USER)?;
        let vals = vals! { "name" => "설비", "user_id" => chief, "member_ids" => vec![member] };
        let job = tx.create(JOB, vals)?;
        let element = part(tx, job, "설계")?;
        let mut tasks = Vec::new();
        for name in ["하나", "둘", "셋"] {
            let vals = vals! { "name" => name, "element_id" => element };
            tasks.push(tx.create(TASK, vals)?);
        }
        Ok(Site {
            chief: Ctx::user(chief),
            member: Ctx::user(member),
            helper: Ctx::user(helper),
            helper_id: helper,
            job,
            element,
            tasks,
        })
    })?;
    Ok((db, site))
}

fn end(db: &mut Db, who: &Ctx, task: i64, is_done: bool) -> Res<()> {
    db.run(who, |tx| tx.set(TASK, task, "is_done", is_done))
}

/// The percent, and how many readings there are.
fn seen(db: &mut Db, site: &Site) -> Res<(String, usize)> {
    step(db, |tx| {
        let percent = tx.dec(ELEMENT, site.element, "percent")?.to_string();
        Ok((
            percent,
            tx.links(ELEMENT, site.element, "progress_ids")?.len(),
        ))
    })
}

fn choose(db: &mut Db, site: &Site) -> Res<()> {
    db.run(&site.chief, |tx| {
        tx.set(ELEMENT, site.element, "way", progress::TASKS)
    })
}

#[test]
fn what_the_team_finishes_is_the_progress() -> Res<()> {
    let (mut db, site) = site()?;
    // Before anybody says that it counts, it doesn't.
    end(&mut db, &site.helper, site.tasks[0], true)?;
    assert_eq!(seen(&mut db, &site)?, ("0".to_string(), 0));
    choose(&mut db, &site)?;
    assert_eq!(seen(&mut db, &site)?, ("33.33".to_string(), 1));
    // Whoever finishes a task need not see the project, and the reading has his name.
    db.run(&site.helper, |tx| {
        assert!(tx.read(ELEMENT, &[site.element], &["percent"]).is_err());
        tx.write(TASK, &site.tasks[1..], vals! { "is_done" => true })
    })?;
    assert_eq!(seen(&mut db, &site)?, ("100".to_string(), 2));
    step(&mut db, |tx| {
        let last = tx.links(ELEMENT, site.element, "progress_ids")?[0];
        assert_eq!(tx.link(MODEL, last, "by_id")?, Some(site.helper_id));
        assert_eq!(tx.text(MODEL, last, "what")?, "3 / 3건");
        assert_eq!(
            tx.date(ELEMENT, site.element, "finished_on")?,
            Some(day(TODAY))
        );
        Ok(())
    })?;
    // One more to do, one open again, and one that doesn't belong to it any more.
    db.run(&site.member, |tx| {
        let vals = vals! { "name" => "넷", "element_id" => site.element };
        tx.create(TASK, vals)
    })?;
    assert_eq!(seen(&mut db, &site)?, ("75".to_string(), 3));
    end(&mut db, &site.member, site.tasks[0], false)?;
    assert_eq!(seen(&mut db, &site)?, ("50".to_string(), 4));
    db.run(&site.member, |tx| tx.delete(TASK, &[site.tasks[0]]))?;
    assert_eq!(seen(&mut db, &site)?, ("66.66".to_string(), 5));
    // What changes nothing writes nothing.
    db.run(&site.member, |tx| {
        tx.set(TASK, site.tasks[1], "name", "이름")
    })?;
    assert_eq!(seen(&mut db, &site)?.1, 5);
    close(db)
}

#[test]
fn nobody_says_it_in_place_of_the_team() -> Res<()> {
    let (mut db, site) = site()?;
    choose(&mut db, &site)?;
    end(&mut db, &site.member, site.tasks[0], true)?;
    let element = site.element;
    for said in [Said::Direct(dec("90")), Said::Done(dec("3"))] {
        let tried = db.run(&site.chief, |tx| {
            progress::write(tx, element, day(TODAY), &said, "봄")
        });
        assert!(tried.is_err());
    }
    for (done, percent) in [(3, "100"), (1, "100"), (2, "66.66")] {
        let vals = vals! {
            "element_id" => element, "date" => day(TODAY), "way" => progress::TASKS, "done" => done,
            "percent" => dec(percent), "what" => format!("{done} / 3건"),
        };
        assert!(
            db.run(&site.chief, |tx| tx.create(MODEL, vals.clone()))
                .is_err()
        );
    }
    // There is no button for it either.
    let tried = db.run(&site.chief, |tx| {
        tx.run_action(
            ELEMENT,
            "measure",
            &[element],
            &vals! { "date" => day(TODAY) },
        )
    });
    assert!(tried.is_err());
    assert_eq!(seen(&mut db, &site)?, ("33.33".to_string(), 1));
    close(db)
}

#[test]
fn a_finished_project_holds_nobody_up() -> Res<()> {
    let (mut db, site) = site()?;
    choose(&mut db, &site)?;
    end(&mut db, &site.helper, site.tasks[0], true)?;
    db.run(&site.chief, |tx| {
        tx.run_action(JOB, "finish", &[site.job], &Vals::new())
    })?;
    end(&mut db, &site.helper, site.tasks[1], true)?;
    assert_eq!(seen(&mut db, &site)?, ("33.33".to_string(), 1));
    db.run(&site.chief, |tx| {
        tx.run_action(JOB, "reopen", &[site.job], &Vals::new())
    })?;
    assert_eq!(seen(&mut db, &site)?, ("66.66".to_string(), 2));
    close(db)
}

#[test]
fn an_element_with_tasks_is_not_split() -> Res<()> {
    let (mut db, site) = site()?;
    let words = refusal(db.run(&site.chief, |tx| {
        let vals = vals! { "name" => "아래", "job_id" => site.job, "parent_id" => site.element };
        tx.create(ELEMENT, vals)
    }));
    assert!(words.contains("팀의 일"), "{words}");
    close(db)
}

/// Nothing would ever come.
#[test]
fn without_a_module_that_counts_it_is_not_offered() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let job = job(tx, "설비")?;
        let own = part(tx, job, "설계")?;
        let words = refusal(tx.attempt(|tx| tx.set(ELEMENT, own, "way", progress::TASKS)));
        assert!(words.contains("팀의 일을 세는 모듈이 없습니다"), "{words}");
        let vals = vals! { "name" => "설치", "job_id" => job, "way" => progress::TASKS };
        assert!(tx.attempt(|tx| tx.create(ELEMENT, vals)).is_err());
        Ok(())
    })?;
    close(db)
}
