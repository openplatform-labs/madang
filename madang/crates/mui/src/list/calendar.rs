//! The data of a calendar: every record with its day. The browser turns the months, so no record is left out.

use super::board::cards::cards;
use super::{days, gantt};
use crate::a2ui::{CalendarData, CalendarItem, Mode, Tone};
use crate::ask::Ask;
use crate::list::table::marks;
use crate::views::{CalendarView, ListView};
use mbase::Res;
use mkernel::{Domain, Tx, Value};

pub struct Shown {
    pub data: CalendarData,
    pub note: Option<String>,
}

/// `chosen` has made sure that the user may see the day.
pub fn shown(
    ask: &Ask,
    tx: &mut Tx,
    view: &ListView,
    calendar: &CalendarView,
    matches: &Domain,
) -> Res<Shown> {
    let (ids, note) = days::first(tx, view, "", matches)?;
    let tones = marks(tx, view, &ids)?;
    let can_move = days::can_move(tx, view, Mode::Calendar)?;
    let on = tx.read(&view.model, &ids, &[&calendar.on])?;
    let cards = cards(ask, tx, view, calendar.into(), &ids)?;
    let mut rows = Vec::new();
    for ((id, day), card) in ids.iter().zip(on.into_iter().flatten()).zip(cards) {
        rows.push(CalendarItem {
            id: card.id,
            label: card.title,
            day: match day {
                Value::Date(day) => day.to_string(),
                _ => String::new(),
            },
            note: card.note,
            badges: card.badges,
            tone: tones.get(id).copied().filter(|tone| *tone != Tone::Neutral),
            locked: can_move && !days::may_write(ask, tx, view, *id)?,
        });
    }
    Ok(Shown {
        data: CalendarData {
            today: tx.today().to_string(),
            label: gantt::label(tx, view, &calendar.on)?,
            rows,
        },
        note,
    })
}
