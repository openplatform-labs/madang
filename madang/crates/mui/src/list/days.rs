//! Records in time: which of them a schedule or a calendar shows, and what happens when one is moved to another day.
//! Both mean the same: the fields are written as on the form, with the same rights.

use crate::a2ui::{Mode, Tone};
use crate::act::{Days, MoveDays};
use crate::ask::Ask;
use crate::form::draft::is_locked;
use crate::list::chosen::{Chosen, here};
use crate::list::{page, paging};
use crate::reply::Reply;
use crate::screen;
use crate::spot::spot;
use crate::views::ListView;
use mbase::{Error, Res};
use mkernel::{Access, Domain, Query, Tx, Vals, Value};

/// More is no picture any more. It is the same for all pictures, so that they show the same records.
pub const MAX_ROWS: usize = 2_000;

/// The records to show, and what to say if these aren't all. `sort` goes before the order of the list.
pub fn first(
    tx: &mut Tx,
    view: &ListView,
    sort: &str,
    matches: &Domain,
) -> Res<(Vec<i64>, Option<String>)> {
    let order = paging::order(tx, view, sort)?;
    let total = tx.count(&view.model, matches.clone())?;
    let few = Query::new(matches.clone()).order(&order).page(0, MAX_ROWS);
    let ids = tx.page(&view.model, &few)?;
    let note = (total > ids.len())
        .then(|| format!("{total}건 가운데 처음 {MAX_ROWS}건만 보입니다. 조건으로 좁히십시오."));
    Ok((ids, note))
}

/// The fields behind the first and the last day, if the picture lets anybody move anything.
fn fields(view: &ListView, mode: Mode) -> Option<[&str; 2]> {
    match (mode, &view.gantt, &view.calendar) {
        (Mode::Gantt, Some(gantt), _) if gantt.can_move => Some([&gantt.start, &gantt.end]),
        (Mode::Calendar, _, Some(calendar)) if calendar.can_move => Some(["", &calendar.on]),
        _ => None,
    }
}

/// Whether the user can move any record at all.
pub fn can_move(tx: &mut Tx, view: &ListView, mode: Mode) -> Res<bool> {
    let Some(fields) = fields(view, mode) else {
        return Ok(false);
    };
    for path in fields.iter().filter(|path| !path.is_empty()) {
        if spot(tx.registry(), &view.model, path)?.field.readonly
            || !tx.may_see(&view.model, path)?
        {
            return Ok(false);
        }
    }
    tx.may(&view.model, Access::Update)
}

/// Whether the user could change this record on its form.
pub fn may_write(ask: &Ask, tx: &mut Tx, view: &ListView, id: i64) -> Res<bool> {
    if !tx.may_record(&view.model, id, Access::Update)? {
        return Ok(false);
    }
    match ask.views.form(&view.model) {
        Ok(form) => Ok(!is_locked(tx, form, id)?),
        Err(_) => Ok(true),
    }
}

/// Writes the days and sends all records again. The browser has already moved the record, so it needs them after a
/// refusal too.
pub fn move_days(ask: &Ask, tx: &mut Tx, reply: &mut Reply, moved: &MoveDays) -> Res<()> {
    let list = here(ask, tx)?;
    match tx.attempt(|tx| carry_out(ask, tx, &list, moved)) {
        Ok(()) => {}
        Err(
            error
            @ (Error::Invalid(_) | Error::Access(_) | Error::NotFound(_) | Error::Conflict(_)),
        ) => reply.notice(Tone::Bad, &error.user_message()),
        Err(error) => return Err(error),
    }
    page::update(ask, tx, reply, list)
}

fn carry_out(ask: &Ask, tx: &mut Tx, list: &Chosen, moved: &MoveDays) -> Res<()> {
    let (view, id) = (list.view, moved.id);
    let model = view.model.as_str();
    screen::must_see(tx, model, id)?;
    let fields = fields(view, list.mode());
    let (Some([start, end]), true) = (fields, can_move(tx, view, list.mode())?) else {
        return Err(Error::Access("여기에서는 옮길 수 없습니다.".to_string()));
    };
    if !may_write(ask, tx, view, id)? {
        return Err(Error::Access(
            "이 날짜를 고칠 권한이 없거나, 지금 상태에서는 고칠 수 없습니다.".to_string(),
        ));
    }
    let (mut now, mut from, mut to) = (Days::default(), moved.from, moved.to);
    if start.is_empty() {
        // There is one day only, whatever else has been sent.
        (from.start, to.start) = (None, None);
    } else {
        now.start = tx.date(model, id, start)?;
    }
    now.end = tx.date(model, id, end)?;
    if !tx.matches(model, id, &view.only)? || now != from {
        return Err(Error::Conflict(
            "그 사이에 다른 사람이 날짜를 바꿨습니다. 지금 상태를 다시 보여 드립니다.".to_string(),
        ));
    }
    if let (Some(first), Some(last)) = (to.start, to.end)
        && first > last
    {
        return Err(Error::Invalid("끝이 시작보다 앞섭니다.".to_string()));
    }
    let mut vals = Vals::new();
    for (path, old, new) in [(start, now.start, to.start), (end, now.end, to.end)] {
        if !path.is_empty() && old != new {
            vals = vals.set(path, new.map_or(Value::Null, Value::Date));
        }
    }
    if vals.iter().next().is_none() {
        return Ok(());
    }
    let seen = tx.int(model, id, "write_seq")?;
    tx.save(model, Some(id), seen, vals)?;
    Ok(())
}
