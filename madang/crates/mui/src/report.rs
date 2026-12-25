//! Tables that a function computes.
//!
//! The answers of the params are in the place of the report, so its address can be kept and shared.
//! `answers::read_place` reads them and `answers::inputs` shows them.

mod page;
mod table;

use crate::answers;
use crate::ask::Ask;
use crate::list::in_one_of;
use crate::place::{Place, ReportPlace};
use crate::reply::Reply;
use crate::screen;
use crate::views::{Report, ReportView};
use mbase::{Error, Res};
use mkernel::Tx;

/// Whether the user sees this report at all.
pub fn may_see(tx: &mut Tx, view: &ReportView) -> Res<bool> {
    in_one_of(tx, &view.groups)
}

/// A report with the answers of the user.
struct Answered<'a> {
    view: &'a ReportView,
    /// Only with params that the report has.
    place: ReportPlace,
    read: answers::Read,
    /// `None` if the answers are wrong.
    report: Option<Report>,
    /// What the function itself has against the answers, such as an end before the start.
    problem: String,
}

pub fn show(ask: &Ask, tx: &mut Tx, reply: &mut Reply, place: &ReportPlace) -> Res<()> {
    let answered = run(ask, tx, place)?;
    page::show(tx, reply, &answered)
}

/// Runs the report again with the answers in `ask.here`. Wrong answers get an error at their input, and the table stays
/// as it was. The columns may change with the answers; then the screen is built again.
pub fn query(ask: &Ask, tx: &mut Tx, reply: &mut Reply) -> Res<()> {
    let place = here(ask)?;
    let answered = run(ask, tx, place)?;
    if page::fits(&answered, place) {
        page::update(tx, reply, &answered)
    } else {
        page::show(tx, reply, &answered)
    }
}

/// The same with some answers changed by one press on `ReportView::shortcuts`.
pub fn answer(ask: &Ask, tx: &mut Tx, reply: &mut Reply, answers: &[(String, String)]) -> Res<()> {
    let shown = here(ask)?;
    let mut place = shown.clone();
    place.put(answers);
    let answered = run(ask, tx, &place)?;
    if page::fits(&answered, shown) {
        page::put_answers(reply, &answered, answers);
        page::update(tx, reply, &answered)
    } else {
        page::show(tx, reply, &answered)
    }
}

/// Runs the report again and shows what the row with this id leads to, or the cell of it that was pressed.
pub fn open_row(ask: &Ask, tx: &mut Tx, reply: &mut Reply, row: &str, cell: &str) -> Res<()> {
    let answered = run(ask, tx, here(ask)?)?;
    let from = Place::Report(answered.place);
    let found = answered.report.and_then(|it| table::opened(it, row, cell));
    match found {
        Some(table::Opened::Outcome(outcome)) => {
            let place = screen::destination(ask, &from, outcome)?;
            screen::show(ask, tx, reply, &place)
        }
        Some(table::Opened::Screen(location)) => {
            screen::show(ask, tx, reply, &Place::parse(&location)?)
        }
        None if row.contains('-') => Err(Error::Invalid(
            "그 사이에 자료가 바뀌어 이 줄이 없습니다. 화면을 새로 고치십시오.".to_string(),
        )),
        None => Err(Error::Invalid("이 줄에서 열 문서가 없습니다.".to_string())),
    }
}

fn here<'a>(ask: &'a Ask<'_>) -> Res<&'a ReportPlace> {
    match &ask.here {
        Place::Report(place) => Ok(place),
        _ => Err(Error::Bug(
            "the event did not happen on a report".to_string(),
        )),
    }
}

fn run<'a>(ask: &Ask<'a>, tx: &mut Tx, given: &ReportPlace) -> Res<Answered<'a>> {
    let view = ask.views.report(&given.key)?;
    if !may_see(tx, view)? {
        return Err(Error::NotFound("찾는 화면이 없습니다.".to_string()));
    }
    let mut place = ReportPlace {
        key: view.key.clone(),
        params: Vec::new(),
    };
    for param in &view.params {
        let answer = given.params.iter().find(|(name, _)| *name == param.name);
        place.params.extend(answer.cloned());
    }
    let read = answers::read_place(tx, &view.params, &place)?;
    let mut answered = Answered {
        view,
        place,
        read,
        report: None,
        problem: String::new(),
    };
    if answered.read.errors.0.is_empty() {
        match (view.run)(tx, &answered.read.vals) {
            Ok(report) => answered.report = Some(report),
            // The user can still ask for less.
            Err(error @ (Error::Invalid(_) | Error::Overflow)) => {
                answered.problem = error.user_message();
            }
            Err(error) => return Err(error),
        }
    }
    Ok(answered)
}
