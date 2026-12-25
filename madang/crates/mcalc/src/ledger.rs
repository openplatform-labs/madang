//! The proved rules of `ledger_core` on Madang's types.

use mbase::{Dec, Error, Res};

pub use ledger_core::{Document, State};

/// Refuses an entry whose debits (`.0`) and credits (`.1`) don't have the same sum, or that has a negative amount.
pub fn check_balanced(lines: &[(Dec, Dec)]) -> Res<()> {
    let mut sizes = Vec::new();
    for (debit, credit) in lines {
        match (u128::try_from(debit.raw()), u128::try_from(credit.raw())) {
            (Ok(debit), Ok(credit)) => sizes.push((debit, credit)),
            _ => {
                return Err(Error::Invalid(
                    "차변과 대변은 0 이상이어야 합니다.".to_string(),
                ));
            }
        }
    }
    if ledger_core::is_balanced(&sizes).ok_or(Error::Overflow)? {
        Ok(())
    } else {
        Err(Error::Invalid(
            "차변 합계와 대변 합계가 같지 않습니다.".to_string(),
        ))
    }
}

/// The number after `last`, which is 0 at the start of a sequence.
pub fn next_number(last: i64) -> Res<i64> {
    let last = u64::try_from(last)
        .map_err(|_| Error::Invalid("마지막 번호는 0 이상이어야 합니다.".to_string()))?;
    let next = ledger_core::next_number(last).and_then(|next| i64::try_from(next).ok());
    next.ok_or(Error::Overflow)
}

pub fn check_move(document: Document, from: State, to: State) -> Res<()> {
    if ledger_core::can_move(document, from, to) {
        Ok(())
    } else {
        Err(Error::Invalid(
            "문서의 현재 상태에서는 할 수 없는 작업입니다.".to_string(),
        ))
    }
}

const STATES: [State; 13] = [
    State::Draft,
    State::Sent,
    State::ToApprove,
    State::Confirmed,
    State::Waiting,
    State::Partial,
    State::Ready,
    State::Done,
    State::Posted,
    State::Open,
    State::Won,
    State::Lost,
    State::Cancelled,
];

/// How a state is stored.
pub fn code(state: State) -> &'static str {
    match state {
        State::Draft => "draft",
        State::Sent => "sent",
        State::ToApprove => "to_approve",
        State::Confirmed => "confirmed",
        State::Waiting => "waiting",
        State::Partial => "partial",
        State::Ready => "ready",
        State::Done => "done",
        State::Posted => "posted",
        State::Open => "open",
        State::Won => "won",
        State::Lost => "lost",
        State::Cancelled => "cancelled",
    }
}

pub fn from_code(text: &str) -> Option<State> {
    STATES.iter().copied().find(|state| code(*state) == text)
}
