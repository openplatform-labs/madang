//! For Cargo: the bodies of `src/lib.rt` without its contracts. Change both; `tools/twin_check.py` compares them.

/// The number after `last`, with no gap. `None` once they have run out.
pub fn next_number(last: u64) -> Option<u64> {
    last.checked_add(1)
}

/// Whether the debits (`.0`) and the credits (`.1`) of an entry have the same sum. `None` if a sum doesn't fit.
pub fn is_balanced(lines: &[(u128, u128)]) -> Option<bool> {
    let mut debit: u128 = 0;
    let mut credit: u128 = 0;
    for &line in lines {
        debit = debit.checked_add(line.0)?;
        credit = credit.checked_add(line.1)?;
    }
    Some(debit == credit)
}

/// `amount / per`, rounded to the nearest whole number and up from a half. `None` if `per` is 0.
/// `half_up-nearest` in `proofs/Rounding.antt` says how near `specs.half_up` is.
pub fn split_half_up(amount: u128, per: u128) -> Option<u128> {
    if per == 0 {
        return None;
    }
    let whole = amount / per;
    let rest = amount % per;
    if rest >= per.saturating_sub(rest) {
        whole.checked_add(1)
    } else {
        Some(whole)
    }
}

/// Divides `total` units over `weights` in proportion. The parts add up to exactly `total`, and each is less than one
/// unit from its exact share. An earlier part is rather too large than a later one, so put the largest weight first.
/// `None` if no weight is above zero, or if `total` times their sum doesn't fit.
pub fn allocate(total: u128, weights: &[u128]) -> Option<Vec<u128>> {
    let mut whole: u128 = 0;
    for &weight in weights {
        whole = whole.checked_add(weight)?;
    }
    if whole == 0 {
        return None;
    }
    let mut parts = Vec::new();
    let mut reached: u128 = 0;
    let mut given: u128 = 0;
    for &weight in weights {
        reached += weight;
        let due = total.checked_mul(reached)?.div_ceil(whole);
        parts.push(due - given);
        given = due;
    }
    Some(parts)
}

/// The kinds of document whose state only moves as `can_move` says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Document {
    /// An invoice, a bill, a payment or another journal entry.
    Entry,
    Sale,
    Purchase,
    /// A receipt, a delivery or one of their moves.
    Transfer,
    Lead,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Draft,
    Sent,
    ToApprove,
    Confirmed,
    /// Nothing is reserved yet.
    Waiting,
    /// Only a part is reserved.
    Partial,
    Ready,
    Done,
    Posted,
    /// A lead that is neither won nor lost.
    Open,
    Won,
    Lost,
    Cancelled,
}

/// Whether a document of this kind may go from one state straight to the other. Staying is not a move.
pub fn can_move(document: Document, from: State, to: State) -> bool {
    use Document::{Entry, Lead, Purchase, Sale, Transfer};
    use State::{
        Cancelled, Confirmed, Done, Draft, Lost, Open, Partial, Posted, Ready, Sent, ToApprove,
        Waiting, Won,
    };
    match (from, to) {
        (Draft, Posted) | (Posted, Draft) => matches!(document, Entry),
        (Draft, Sent | Confirmed) | (Sent, Confirmed) => matches!(document, Sale | Purchase),
        (Sent | Confirmed, Cancelled) => matches!(document, Sale | Purchase),
        (Sent, Draft) => matches!(document, Sale),
        (Draft | Sent, ToApprove) => matches!(document, Purchase),
        (ToApprove, Confirmed | Cancelled) => matches!(document, Purchase),
        (Draft, Waiting | Ready) => matches!(document, Transfer),
        (Waiting, Partial | Ready) => matches!(document, Transfer),
        (Partial, Waiting | Ready) => matches!(document, Transfer),
        (Ready, Waiting | Partial) => matches!(document, Transfer),
        (Waiting | Partial | Ready, Done | Cancelled) => matches!(document, Transfer),
        (Draft, Cancelled) => matches!(document, Entry | Sale | Purchase | Transfer),
        (Cancelled, Draft) => matches!(document, Entry | Sale | Purchase),
        (Open, Won | Lost) | (Won | Lost, Open) => matches!(document, Lead),
        _ => false,
    }
}
