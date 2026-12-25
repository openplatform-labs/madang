//! The states that transfers and their lines share.

use mbase::Res;
use mcalc::ledger::{self, Document, State};
use mkernel::*;

pub(crate) const LABELS: [(&str, &str); 6] = [
    ("draft", "작성 중"),
    ("waiting", "재고 대기"),
    ("partial", "일부 준비"),
    ("ready", "준비됨"),
    ("done", "완료"),
    ("cancelled", "취소"),
];

/// Confirmed and still to be done.
pub(crate) const OPEN: [&str; 3] = ["waiting", "partial", "ready"];
pub(crate) const UNFINISHED: [&str; 4] = ["draft", "waiting", "partial", "ready"];

pub(crate) fn is_open(state: &str) -> bool {
    OPEN.contains(&state)
}

/// Moves a transfer or a line of it on, if the rules of `mcalc::ledger` allow it.
pub(crate) fn put(tx: &mut Tx, model: &str, id: i64, to: State) -> Res<()> {
    let from = tx.text(model, id, "state")?;
    let from = ledger::from_code(&from).unwrap_or(State::Draft);
    if from == to {
        return Ok(());
    }
    // A fresh plan waits until its goods are looked for, however short that is.
    if from == State::Draft && (to == State::Partial || to == State::Done) {
        put(tx, model, id, State::Waiting)?;
        return put(tx, model, id, to);
    }
    ledger::check_move(Document::Transfer, from, to)?;
    tx.set(model, id, "state", ledger::code(to))
}
