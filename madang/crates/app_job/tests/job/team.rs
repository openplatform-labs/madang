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
        model: TASK.to_string(),
        link: "element_id".to_string(),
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

/// Who buys may see every project, to choose one on an order. That is no part in it.
#[test]
fn only_who_has_a_part_joins() -> Res<()> {
    let (mut db, site) = site()?;
    choose(&mut db, &site)?;
    let (buyer, other_chief) = step(&mut db, |tx| {
        let mut person = |login: &str, codes: &[&str]| {
            let mut groups = Vec::new();
            for code in codes {
                groups.push(tx.find("res.groups", field("code").eq(*code))?.unwrap());
            }
            let vals = vals! { "name" => login, "login" => login, "password" => "x", "group_ids" => groups };
            tx.create("res.users", vals)
        };
        Ok((
            person("buyer", &[app_purchase::USER])?,
            person("other", &[app_purchase::USER, OWNER])?,
        ))
    })?;
    for who in [buyer, other_chief] {
        let ctx = Ctx::user(who);
        db.run(&ctx, |tx| {
            assert!(tx.read(ELEMENT, &[site.element], &["name"]).is_ok());
            Ok(())
        })?;
        let vals = vals! { "name" => "끼어듦", "is_done" => true, "element_id" => site.element };
        let words = refusal(db.run(&ctx, |tx| tx.create(TASK, vals.clone())));
        assert!(
            words.contains("이을 수 없습니다") && !words.contains("설계"),
            "{words}"
        );
        // Neither later, nor when a script writes it for him.
        let own = db.run(&ctx, |tx| tx.create(TASK, vals! { "name" => "내 일" }))?;
        for is_sudo in [false, true] {
            let tried = db.run(&ctx, |tx| {
                let join = |tx: &mut Tx| tx.set(TASK, own, "element_id", site.element);
                if is_sudo { tx.sudo(join) } else { join(tx) }
            });
            assert!(tried.is_err());
        }
        // Nor from the side of the element.
        let tried = db.run(&ctx, |tx| {
            tx.sudo(|tx| tx.set(ELEMENT, site.element, "team_ids", vec![Cmd::Link(own)]))
        });
        assert!(tried.is_err());
        // Nor by saying it by hand.
        step(&mut db, |tx| {
            tx.set(ELEMENT, site.element, "way", progress::QUANTITY)?;
            tx.set(ELEMENT, site.element, "goal", dec("3"))
        })?;
        let tried = db.run(&ctx, |tx| {
            progress::write(tx, site.element, day(TODAY), &Said::Done(dec("3")), "")
        });
        let measured = refusal(tried);
        assert!(!measured.is_empty());
        let vals =
            vals! { "element_id" => site.element, "date" => day(TODAY), "hours" => dec("8") };
        let tried = refusal(db.run(&ctx, |tx| tx.create("job.time", vals.clone())));
        assert!(!tried.is_empty() && !tried.contains("설계"), "{tried}");
        if who == other_chief {
            assert!(measured.contains("진척을 적을 수 없습니다"), "{measured}");
            assert!(tried.contains("시간을 적을 수 없습니다"), "{tried}");
        }
        choose(&mut db, &site)?;
    }
    assert_eq!(seen(&mut db, &site)?, ("0".to_string(), 0));
    // Once he helps there he may, and what he has joined stays when he leaves.
    let ctx = Ctx::user(other_chief);
    let own = db.run(&ctx, |tx| tx.create(TASK, vals! { "name" => "도움" }))?;
    step(&mut db, |tx| {
        tx.set(JOB, site.job, "member_ids", vec![other_chief])
    })?;
    db.run(&ctx, |tx| tx.set(TASK, own, "element_id", site.element))?;
    step(&mut db, |tx| {
        tx.set(JOB, site.job, "member_ids", Vec::<i64>::new())
    })?;
    end(&mut db, &ctx, own, true)?;
    assert_eq!(seen(&mut db, &site)?.0, "25");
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
