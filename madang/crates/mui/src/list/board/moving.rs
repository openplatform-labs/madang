//! What happens when a card is moved.

use super::{extra, order, rights};
use crate::a2ui::Tone;
use crate::act::{self, Move};
use crate::ask::Ask;
use crate::dialog;
use crate::extras;
use crate::list::chosen::{Chosen, here};
use crate::list::days::may_write;
use crate::list::key::key_of;
use crate::list::page;
use crate::place::record_id;
use crate::reply::Reply;
use crate::screen;
use crate::spot::{options, spot};
use crate::views::{BoardView, ListView, Moves};
use mbase::{Error, Res};
use mkernel::{Access, Action, Kind, Outcome, Query, Tx, Vals, Value, field, vals};

/// What came of a move.
enum Step<'a> {
    Taken(Outcome),
    /// The action has a question for the user first, so nothing has happened yet.
    Asked(&'a Action),
}

/// Does what `BoardView::moves` says and sends all columns again. The browser has already put the card into the new
/// column, so it needs them after a refusal too.
pub fn move_card(ask: &Ask, tx: &mut Tx, reply: &mut Reply, moved: &Move) -> Res<()> {
    let list = here(ask, tx)?;
    let Some(board) = &list.view.board else {
        return Err(refusal("이 목록에는 보드가 없습니다."));
    };
    if moved.is_confirmed {
        reply.close_dialog();
    }
    let by = extras::grouped(tx, &list.view.model, &list.query.group)?;
    let step = tx.attempt(|tx| match &by {
        Some(extra) => {
            extra::carry_out(ask, tx, &list, extra, moved).map(|()| Step::Taken(Outcome::Done))
        }
        None => carry_out(ask, tx, &list, board, moved),
    });
    let step = match step {
        Ok(step) => step,
        Err(
            error
            @ (Error::Invalid(_) | Error::Access(_) | Error::NotFound(_) | Error::Conflict(_)),
        ) => {
            reply.notice(Tone::Bad, &error.user_message());
            Step::Taken(Outcome::Done)
        }
        Err(error) => return Err(error),
    };
    let model = list.view.model.as_str();
    page::update(ask, tx, reply, list)?;
    let outcome = match step {
        Step::Taken(outcome) => outcome,
        Step::Asked(action) => {
            let subject = tx.label(model, moved.card)?;
            let yes = act::answer_card(&ask.here, moved);
            dialog::question(ask, reply, model, action, subject, yes);
            return Ok(());
        }
    };
    match outcome {
        Outcome::Done => Ok(()),
        Outcome::Notice(text) => {
            reply.notice(Tone::Good, &text);
            Ok(())
        }
        outcome => screen::after(ask, tx, reply, model, &[moved.card], outcome),
    }
}

fn carry_out<'a>(
    ask: &Ask,
    tx: &mut Tx<'a>,
    list: &Chosen,
    board: &BoardView,
    moved: &Move,
) -> Res<Step<'a>> {
    let (view, card) = (list.view, moved.card);
    screen::must_see(tx, &view.model, card)?;
    if !tx.matches(&view.model, card, &view.only)?
        || column_of(tx, view, board, card)? != moved.from
    {
        return Err(Error::Conflict(
            "그 사이에 다른 사람이 옮긴 카드입니다. 지금 상태를 다시 보여 드립니다.".to_string(),
        ));
    }
    let is_new_column = moved.from != moved.to;
    let mut step = Step::Taken(Outcome::Done);
    if is_new_column {
        step = change_column(ask, tx, view, board, moved)?;
    }
    let may_order = rights::can_reorder(tx, view, board)? && may_write(ask, tx, view, card)?;
    if !may_order && !is_new_column {
        return Err(refusal("이 보드에서는 카드의 순서를 바꿀 수 없습니다."));
    }
    // An action may have asked first, or have brought the card somewhere else.
    if may_order && column_of(tx, view, board, card)? == moved.to {
        put_in_place(tx, list, board, moved)?;
    }
    Ok(step)
}

fn column_of(tx: &mut Tx, view: &ListView, board: &BoardView, card: i64) -> Res<String> {
    let found = tx.read(&view.model, &[card], &[&board.by])?;
    let value = found.into_iter().flatten().next();
    Ok(key_of(&value.unwrap_or_default()))
}

fn change_column<'a>(
    ask: &Ask,
    tx: &mut Tx<'a>,
    view: &ListView,
    board: &BoardView,
    moved: &Move,
) -> Res<Step<'a>> {
    let value = value_of(tx, view, board, &moved.to)?;
    if !rights::takes_cards(tx, view, board, &value)? {
        return Err(refusal("이 칸으로는 카드를 옮길 수 없습니다."));
    }
    let model = view.model.as_str();
    let offered = tx.actions(model, moved.card)?;
    let (action, args) = match &board.moves {
        Moves::Never => return Err(refusal("이 보드에서는 카드를 옮길 수 없습니다.")),
        Moves::Write => {
            if !may_write(ask, tx, view, moved.card)? {
                return Err(refusal("이 카드는 옮길 수 없습니다."));
            }
            let seen = tx.int(model, moved.card, "write_seq")?;
            let vals = Vals::new().set(&board.by, value);
            tx.save(model, Some(moved.card), seen, vals)?;
            return Ok(Step::Taken(Outcome::Done));
        }
        Moves::Action(action) => (Some(action), vals! { "value" => value }),
        Moves::Each(pairs) => {
            let fits = |action: &String| offered.iter().any(|one| one.name == *action);
            let mut ways = pairs.iter().filter(|(option, _)| *option == moved.to);
            let way = ways.find(|(_, action)| fits(action));
            (way.map(|(_, action)| action), Vals::new())
        }
    };
    let action = action.and_then(|name| offered.iter().find(|one| one.name == *name));
    let Some(action) = action else {
        return Err(refusal("지금 상태에서는 이 칸으로 옮길 수 없습니다."));
    };
    if let Some(name) = ask.views.button(model, &action.name).asks {
        return Ok(Step::Taken(Outcome::Dialog { name, args }));
    }
    if !action.question.is_empty() && !moved.is_confirmed {
        return Ok(Step::Asked(action));
    }
    let outcome = tx.run_action(model, &action.name, &[moved.card], &args)?;
    Ok(Step::Taken(outcome))
}

/// The value behind the id of a column. It must be one that the field can have and the user may see.
fn value_of(tx: &mut Tx, view: &ListView, board: &BoardView, key: &str) -> Res<Value> {
    if key.is_empty() {
        return Ok(Value::Null);
    }
    let field = spot(tx.registry(), &view.model, &board.by)?.field;
    let found = match &field.kind {
        Kind::Choice(_) => options(field)
            .iter()
            .find(|(option, _)| option == key)
            .map(|(option, _)| Value::Text(option.clone())),
        Kind::One { to } => match record_id(key) {
            Ok(id) if tx.may_record(to, id, Access::Read)? => Some(Value::Ref(id)),
            _ => None,
        },
        _ => None,
    };
    found.ok_or_else(|| refusal("없는 칸입니다."))
}

/// Gives the card a number between its new neighbours. Where there is none left, the cards above it move up: these are
/// few, since the user has seen them.
fn put_in_place(tx: &mut Tx, list: &Chosen, board: &BoardView, moved: &Move) -> Res<()> {
    let model = list.view.model.as_str();
    let value = value_of(tx, list.view, board, &moved.to)?;
    // Also the cards that the conditions of the user hide. They keep their places.
    let column = field(&board.by).eq(value).and(list.view.only.clone());
    let order = order(tx, list, board)?;
    let mut ids = tx.page(model, &Query::new(column).order(&order))?;
    ids.retain(|id| *id != moved.card);
    let above = match moved.after {
        Some(after) => ids.iter().position(|id| *id == after),
        None => None,
    };
    let above = above.map_or(0, |place| place.saturating_add(1));
    ids.truncate(above.saturating_add(1));
    let mut numbers = Vec::new();
    for row in tx.read(model, &ids, &[&board.sequence])? {
        numbers.push(match row.first() {
            Some(Value::Int(number)) => *number,
            _ => 0,
        });
    }
    let below = numbers.get(above).copied();
    let last = above.checked_sub(1).and_then(|place| numbers.get(place));
    let own = match (last.copied(), below) {
        (None, None) => return Ok(()),
        (None, Some(below)) => below.saturating_sub(1),
        (Some(last), None) => last.saturating_add(1),
        (Some(last), Some(below)) if below.saturating_sub(last) > 1 => last.saturating_add(1),
        (Some(_), Some(below)) => below.saturating_sub(1),
    };
    let mut changes = vec![(moved.card, own)];
    let (mut old_below, mut new_below) = (None, own);
    for (id, old) in ids.iter().zip(&numbers).take(above).rev() {
        // Cards with the same number stand in the usual order, and still do with another one.
        if old_below != Some(*old) {
            if *old < new_below {
                break;
            }
            new_below = new_below.saturating_sub(1);
        }
        old_below = Some(*old);
        changes.push((*id, new_below));
    }
    // The user may move this card; that others give way is not a change of theirs.
    tx.sudo(|tx| {
        for (id, number) in changes {
            tx.write(model, &[id], Vals::new().set(&board.sequence, number))?;
        }
        Ok(())
    })
}

pub(super) fn refusal(text: &str) -> Error {
    Error::Invalid(text.to_string())
}
