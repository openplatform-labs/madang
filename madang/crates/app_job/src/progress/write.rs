//! Writing a reading: what is said, what it comes to, and that it stays.

use super::{DIRECT, MODEL, QUANTITY, STEPS, TASKS, steps, tally};
use crate::{MANAGER, USER, element, must, refuse, snapshot};
use mbase::{Date, Dec, Error, Res, Round};
use mkernel::*;
use mui::AskedRow;

/// What somebody says about an element. All of it is counted from the beginning.
#[derive(Debug, Clone)]
pub enum Said {
    Done(Dec),
    /// The steps that are finished.
    Steps(Vec<i64>),
    /// In percent.
    Direct(Dec),
    /// What the team has finished by now. There is nothing to say, it is counted.
    Tasks,
}

struct Told {
    way: &'static str,
    done: Option<Dec>,
    percent: Dec,
    steps: Vec<i64>,
    what: String,
}

/// Writes down how far an element is, with the rights of the user.
pub fn write(tx: &mut Tx, element: i64, date: Date, said: &Said, note: &str) -> Res<i64> {
    let told = tell(tx, element, said)?;
    if told.way != tx.text(element::MODEL, element, "way")? {
        return Err(refuse(
            "이 작업의 진척을 재는 법이 그 사이에 바뀌었습니다. 다시 적으십시오.",
        ));
    }
    let vals = vals! {
        "element_id" => element,
        "date" => date,
        "way" => told.way,
        "done" => told.done,
        "percent" => told.percent,
        "step_ids" => told.steps,
        "what" => told.what,
        "note" => note,
    };
    tx.create(MODEL, vals)
}

fn tell(tx: &mut Tx, element: i64, said: &Said) -> Res<Told> {
    match said {
        Said::Done(done) => {
            let goal = tx.dec(element::MODEL, element, "goal")?;
            if !goal.is_positive() {
                return Err(refuse("작업을 열어 '할 수량'을 먼저 적으십시오."));
            }
            let unit = tx.text(element::MODEL, element, "goal_unit")?;
            let what = format!("{} / {} {unit}", done.shown(), goal.shown());
            Ok(Told {
                way: QUANTITY,
                done: Some(*done),
                percent: part(*done, goal)?,
                steps: Vec::new(),
                what: what.trim_end().to_string(),
            })
        }
        Said::Steps(finished) => {
            let (mut percent, mut own, mut names) = (Dec::ZERO, Vec::new(), Vec::new());
            for (id, name, share) in steps::of(tx, element)? {
                if finished.contains(&id) {
                    percent = percent.add(share)?;
                    own.push(id);
                    names.push(name);
                }
            }
            Ok(Told {
                way: STEPS,
                done: None,
                percent,
                steps: own,
                what: names.join(", "),
            })
        }
        Said::Tasks => {
            let (done, all) = tally::counted(tx, element)?;
            if all == 0 {
                return Err(tally::nothing());
            }
            let (count, goal) = (Dec::from_int(done)?, Dec::from_int(all)?);
            Ok(Told {
                way: TASKS,
                done: Some(count),
                percent: part(count, goal)?,
                steps: Vec::new(),
                what: format!("{done} / {all}건"),
            })
        }
        Said::Direct(percent) => Ok(Told {
            way: DIRECT,
            done: None,
            percent: *percent,
            steps: Vec::new(),
            what: String::new(),
        }),
    }
}

/// What it would come to, in percent.
pub(super) fn share(tx: &mut Tx, element: i64, said: &Said) -> Res<Dec> {
    Ok(tell(tx, element, said)?.percent)
}

/// Rounded down, so that nothing is finished before it is.
fn part(done: Dec, goal: Dec) -> Res<Dec> {
    done.mul_div(Dec::from(100), goal)?
        .round_step(Dec::parse("0.01")?, Round::Down)
}

/// Holds for whatever writes one, a program too.
pub(super) fn check(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let element = must(tx.link(MODEL, *id, "element_id")?, "작업")?;
        let date = must(tx.date(MODEL, *id, "date")?, "잰 날")?;
        if !tx.flag(element::MODEL, element, "is_leaf")? {
            return Err(refuse(
                "진척은 맨 아래 작업에만 적습니다. 위 작업은 아래 작업에서 셈합니다.",
            ));
        }
        if date > tx.today() {
            return Err(refuse("'잰 날'은 오늘보다 늦을 수 없습니다."));
        }
        let percent = tx.dec(MODEL, *id, "percent")?;
        if percent.is_negative() || percent > Dec::from(100) {
            return Err(refuse(
                "진척은 0부터 100까지입니다. 한 수량이 할 수량보다 많으면 작업의 '할 수량'을 고치십시오.",
            ));
        }
        let way = check_told(tx, *id, element)?;
        if way == DIRECT {
            check_direct(tx, *id, element)?;
        }
        // Who finishes a task need not see the project. Who has joined it was asked then.
        if way != TASKS {
            element::check_part(tx, element, "진척을 적을")?;
        }
        check_author(tx, MODEL, *id)?;
        let own = must(tx.link(element::MODEL, element, "job_id")?, "프로젝트")?;
        snapshot::check_open(tx, own, date)?;
    }
    Ok(())
}

/// A reading says what comes out of what was counted, in the way of its element, whoever wrote it and how. Gives that way.
fn check_told(tx: &mut Tx, id: i64, element: i64) -> Res<&'static str> {
    let mut steps = tx.links(MODEL, id, "step_ids")?;
    let done = tx.dec(MODEL, id, "done")?;
    let percent = tx.dec(MODEL, id, "percent")?;
    let said = match tx.text(element::MODEL, element, "way")?.as_str() {
        QUANTITY => Said::Done(done),
        STEPS => Said::Steps(steps.clone()),
        TASKS => Said::Tasks,
        _ => Said::Direct(percent),
    };
    let mut told = tell(tx, element, &said)?;
    steps.sort_unstable();
    told.steps.sort_unstable();
    if told.way != tx.text(MODEL, id, "way")?
        || told.done.unwrap_or_default() != done
        || told.percent != percent
        || told.steps != steps
        || told.what != tx.text(MODEL, id, "what")?
    {
        return Err(refuse(
            "적은 진척이 이 작업의 진척 재는 법에서 셈한 것과 다릅니다. '진척 적기'로 다시 적으십시오.",
        ));
    }
    Ok(told.way)
}

/// Nobody writes in the name of somebody else. The program itself is in no group.
pub(crate) fn check_author(tx: &mut Tx, model: &str, id: i64) -> Res<()> {
    if tx.has_group(USER)? && tx.link(model, id, "by_id")? != Some(tx.uid()) {
        return Err(refuse("'적은 사람'은 자기 자신이어야 합니다."));
    }
    Ok(())
}

/// There is nothing to count, so whoever answers for the project says it, and why.
fn check_direct(tx: &mut Tx, id: i64, element: i64) -> Res<()> {
    let chief = tx.link(element::MODEL, element, "job_id.user_id")?;
    // The program itself is in no group.
    let is_person = tx.has_group(USER)?;
    if is_person && chief != Some(tx.uid()) && !tx.has_group(MANAGER)? {
        return Err(refuse(
            "이 작업의 진척은 프로젝트 책임자가 적습니다. 함께 적으려면 진척 재는 법을 수량이나 단계로 바꾸십시오.",
        ));
    }
    if tx.text(MODEL, id, "note")?.trim().is_empty() {
        return Err(refuse(
            "'근거'를 적으십시오. 무엇을 보고 정한 비율인지입니다.",
        ));
    }
    Ok(())
}

pub(super) fn keep(_: &mut Tx, _: &[i64]) -> Res<()> {
    Err(refuse(
        "적은 진척은 고치지 않습니다. 틀렸으면 같은 날로 다시 적으십시오. 나중에 적은 것으로 셉니다.",
    ))
}

pub(super) fn leaves(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = must(tx.link(MODEL, *id, "job_id")?, "프로젝트")?;
        let date = must(tx.date(MODEL, *id, "date")?, "잰 날")?;
        snapshot::check_open(tx, own, date)?;
        let element = must(tx.link(MODEL, *id, "element_id")?, "작업")?;
        let percent = tx.dec(MODEL, *id, "percent")?.shown();
        tx.post(
            element::MODEL,
            element,
            &format!("진척을 지움: {date}에 적은 {percent}%"),
        )?;
    }
    Ok(())
}

/// The dialog, filled with what was said the last time.
pub(crate) fn prefill(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    let [element] = ids else {
        return Ok(Vals::new());
    };
    let way = tx.text(element::MODEL, *element, "way")?;
    let last = Query::new(field("element_id").eq(*element)).page(0, 1);
    let last = tx.page(MODEL, &last)?.first().copied();
    let mut vals = vals! { "date" => tx.today() };
    match way.as_str() {
        STEPS => {
            let finished = match last {
                Some(last) => tx.links(MODEL, last, "step_ids")?,
                None => Vec::new(),
            };
            let mut rows = Vec::new();
            for (id, name, share) in steps::of(tx, *element)? {
                let is_done = finished.contains(&id);
                let cells = vals! {
                    "step" => format!("{name} ({}%)", share.shown()),
                    "is_done" => is_done,
                };
                rows.push(AskedRow::new(id, cells).cmd());
            }
            vals.put("steps", rows);
        }
        _ => {
            if let Some(last) = last.filter(|_| way == QUANTITY) {
                vals.put("done", tx.dec(MODEL, last, "done")?);
            } else if let Some(last) = last {
                vals.put("percent", tx.dec(MODEL, last, "percent")?);
            }
        }
    }
    Ok(vals)
}

pub(super) fn action(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let [element] = ids else {
        return Err(refuse("작업 하나를 고르십시오."));
    };
    if !args.has("date") {
        return Ok(Outcome::Dialog {
            name: "job.measure".to_string(),
            args: Vals::new(),
        });
    }
    let said = match tx.text(element::MODEL, *element, "way")?.as_str() {
        QUANTITY => Said::Done(args.dec("done").map_err(|_| empty("한 수량"))?),
        STEPS => {
            let mut finished = Vec::new();
            for row in args.rows("steps") {
                if row.flag("is_done") {
                    finished.push(row.link("id")?);
                }
            }
            Said::Steps(finished)
        }
        TASKS => Said::Tasks,
        _ => Said::Direct(args.dec("percent").map_err(|_| empty("진척(%)"))?),
    };
    write(tx, *element, args.date("date")?, &said, &args.text("note"))?;
    Ok(Outcome::Done)
}

fn empty(what: &str) -> Error {
    Error::Invalid(format!("'{what}'을(를) 적으십시오."))
}
