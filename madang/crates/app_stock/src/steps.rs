//! Confirming and cancelling transfers, and their state, which follows from their lines.

use crate::{moves, refuse, release, reserve, state, transfer};
use mbase::Res;
use mcalc::ledger::State;
use mkernel::*;
use std::collections::BTreeSet;

/// Confirms a draft: from now on its goods are expected, or set aside as far as they are there.
pub fn confirm(tx: &mut Tx, transfer: i64) -> Res<()> {
    crate::work(tx, |tx| {
        let drafts = moves::of(tx, transfer, &["draft"])?;
        if drafts.is_empty() {
            return Err(refuse("품목이 없습니다. 상품과 수량을 먼저 적으십시오."));
        }
        state::put(tx, transfer::MODEL, transfer, State::Waiting)?;
        confirm_moves(tx, &drafts)
    })
}

pub(crate) fn confirm_moves(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        state::put(tx, moves::MODEL, *id, State::Waiting)?;
    }
    reserve::settle_for(tx, ids)
}

/// Cancels a transfer that isn't done. What was set aside for it goes to those who wait.
pub fn cancel(tx: &mut Tx, transfer: i64) -> Res<()> {
    crate::work(tx, |tx| {
        if tx.text(transfer::MODEL, transfer, "state")? == "done" {
            return Err(refuse(
                "끝난 입출고는 취소할 수 없습니다. 반품으로 되돌리십시오.",
            ));
        }
        let open = moves::of(tx, transfer, &state::UNFINISHED)?;
        cancel_moves(tx, &open)?;
        state::put(tx, transfer::MODEL, transfer, State::Cancelled)
    })
}

/// Cancels lines, and the transfers of which nothing is left.
pub(crate) fn cancel_moves(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        release::all(tx, *id)?;
        state::put(tx, moves::MODEL, *id, State::Cancelled)?;
    }
    reserve::settle_for(tx, ids)
}

/// Sets the state of a confirmed transfer from those of its lines. If one of them has only just been added, it is
/// confirmed in a moment, and then this runs again.
pub(crate) fn refresh(tx: &mut Tx, transfer: i64) -> Res<()> {
    let is_draft = tx.text(transfer::MODEL, transfer, "state")? == "draft";
    match state_of(tx, transfer)? {
        Some(state) if state != State::Draft && (!is_draft || state == State::Cancelled) => {
            state::put(tx, transfer::MODEL, transfer, state)
        }
        _ => Ok(()),
    }
}

/// What the lines of a transfer come to, if it has any.
pub(crate) fn state_of(tx: &mut Tx, transfer: i64) -> Res<Option<State>> {
    let mut states = BTreeSet::new();
    for id in tx.links(transfer::MODEL, transfer, "move_ids")? {
        states.insert(tx.text(moves::MODEL, id, "state")?);
    }
    let has = |state: &str| states.contains(state);
    Ok(if has("draft") {
        Some(State::Draft)
    } else if has("partial") || (has("ready") && has("waiting")) {
        Some(State::Partial)
    } else if has("waiting") {
        Some(State::Waiting)
    } else if has("ready") {
        Some(State::Ready)
    } else if has("done") {
        Some(State::Done)
    } else if has("cancelled") {
        Some(State::Cancelled)
    } else {
        None
    })
}

pub(crate) fn confirm_action(tx: &mut Tx, ids: &[i64], _args: &Vals) -> Res<Outcome> {
    for id in ids {
        confirm(tx, *id)?;
    }
    Ok(Outcome::Done)
}

pub(crate) fn cancel_action(tx: &mut Tx, ids: &[i64], _args: &Vals) -> Res<Outcome> {
    for id in ids {
        cancel(tx, *id)?;
    }
    Ok(Outcome::Done)
}

/// Gives this transfer what others have set aside, as far as it lies there.
pub(crate) fn claim_action(tx: &mut Tx, ids: &[i64], _args: &Vals) -> Res<Outcome> {
    crate::work(tx, |tx| {
        let mut found = false;
        for id in ids {
            for id in moves::of(tx, *id, &["waiting", "partial"])? {
                found |= release::claim(tx, id)?;
            }
        }
        if !found {
            return Err(refuse(
                "다른 입출고가 예약한 재고가 없습니다. 입고를 기다려야 합니다.",
            ));
        }
        Ok(Outcome::Notice(
            "다른 입출고가 예약한 재고를 먼저 배정했습니다.".to_string(),
        ))
    })
}
