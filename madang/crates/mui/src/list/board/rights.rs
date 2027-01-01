//! Who may move which card where. The browser only uses it to show what is possible; a move is checked again.

use crate::ask::Ask;
use crate::extras;
use crate::list::days::may_write;
use crate::list::key::key_of;
use crate::spot::spot;
use crate::views::{BoardView, ListView, Moves};
use mbase::Res;
use mkernel::{Access, Tx, Value};

/// Whether the user can move any card at all.
pub fn can_move(tx: &mut Tx, view: &ListView, board: &BoardView) -> Res<bool> {
    if can_reorder(tx, view, board)? {
        return Ok(true);
    }
    // By what the company has added, if somebody puts the board in columns by that.
    if tx.may(&view.model, Access::Update)? && !extras::choices(tx, &view.model)?.is_empty() {
        return Ok(true);
    }
    match &board.moves {
        Moves::Never => Ok(false),
        Moves::Write => can_write(tx, view, board),
        Moves::Action(action) => tx.may_use(&view.model, action),
        Moves::Each(pairs) => {
            for (_, action) in pairs {
                if tx.may_use(&view.model, action)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    }
}

/// Whether cards can come into the column with this value.
pub fn takes_cards(tx: &mut Tx, view: &ListView, board: &BoardView, key: &Value) -> Res<bool> {
    match &board.moves {
        Moves::Never => Ok(false),
        Moves::Write => {
            let is_required = spot(tx.registry(), &view.model, &board.by)?.field.required;
            Ok(!(key.is_empty() && is_required) && can_write(tx, view, board)?)
        }
        Moves::Action(action) => Ok(!key.is_empty() && tx.may_use(&view.model, action)?),
        Moves::Each(pairs) => {
            let key = key_of(key);
            for (option, action) in pairs {
                if *option == key && tx.may_use(&view.model, action)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    }
}

/// Whether the user can move this card, be it only within its column.
pub fn may_leave(ask: &Ask, tx: &mut Tx, view: &ListView, board: &BoardView, id: i64) -> Res<bool> {
    let by_hand = can_reorder(tx, view, board)? || matches!(board.moves, Moves::Write);
    if by_hand && may_write(ask, tx, view, id)? {
        return Ok(true);
    }
    let wanted: Vec<&str> = match &board.moves {
        Moves::Never | Moves::Write => return Ok(false),
        Moves::Action(action) => vec![action.as_str()],
        Moves::Each(pairs) => pairs.iter().map(|(_, action)| action.as_str()).collect(),
    };
    let offered = tx.actions(&view.model, id)?;
    Ok(offered
        .iter()
        .any(|action| wanted.contains(&action.name.as_str())))
}

/// The order of the cards is kept in a field of theirs.
pub fn can_reorder(tx: &mut Tx, view: &ListView, board: &BoardView) -> Res<bool> {
    Ok(!board.sequence.is_empty()
        && tx.may_see(&view.model, &board.sequence)?
        && tx.may(&view.model, Access::Update)?)
}

fn can_write(tx: &mut Tx, view: &ListView, board: &BoardView) -> Res<bool> {
    let is_readonly = spot(tx.registry(), &view.model, &board.by)?.field.readonly;
    Ok(!is_readonly && tx.may(&view.model, Access::Update)?)
}
