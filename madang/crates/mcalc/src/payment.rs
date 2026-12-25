//! Matching what is owed with what was paid, and what is still open.

use mbase::{Date, Dec, Error, Res};

/// The open amount of one side of an account, above zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Open {
    pub id: i64,
    pub due: Date,
    pub amount: Dec,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match {
    pub debit: i64,
    pub credit: i64,
    pub amount: Dec,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchedWith {
    /// Money, or an entry of the bank.
    Payment,
    /// The refund of an invoice.
    Refund,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentState {
    NotPaid,
    Partial,
    Paid,
    /// Settled by refunds alone.
    Reversed,
}

/// Settles the earliest due first, by `(due, id)` on both sides, until one side is used up.
pub fn pair_up(debits: &[Open], credits: &[Open]) -> Res<Vec<Match>> {
    let mut debits = by_due(debits)?.into_iter();
    let mut credits = by_due(credits)?.into_iter();
    let mut matches = Vec::new();
    let mut pair = (debits.next(), credits.next());
    while let (Some(debit), Some(credit)) = pair {
        let amount = debit.amount.min(credit.amount);
        matches.push(Match {
            debit: debit.id,
            credit: credit.id,
            amount,
        });
        let debit = reduced(debit, amount)?.or_else(|| debits.next());
        let credit = reduced(credit, amount)?.or_else(|| credits.next());
        pair = (debit, credit);
    }
    Ok(matches)
}

/// What is open of an amount after its matches. All are above zero, or `total` is zero.
pub fn residual(total: Dec, matched: &[Dec]) -> Res<Dec> {
    let left = total.sub(Dec::sum(matched)?)?;
    if left.is_negative() || matched.iter().any(|amount| !amount.is_positive()) {
        return Err(Error::Invalid(
            "맞춘 금액이 남은 금액보다 크거나 0 이하입니다.".to_string(),
        ));
    }
    Ok(left)
}

/// For a posted invoice. Any other is `NotPaid`.
pub fn state(residual: Dec, matches: &[MatchedWith]) -> PaymentState {
    let only_refunds = matches.iter().all(|with| *with == MatchedWith::Refund);
    match (residual.is_zero(), matches.is_empty()) {
        (true, false) if only_refunds => PaymentState::Reversed,
        (true, _) => PaymentState::Paid,
        (false, false) => PaymentState::Partial,
        (false, true) => PaymentState::NotPaid,
    }
}

fn by_due(open: &[Open]) -> Res<Vec<Open>> {
    if open.iter().any(|open| !open.amount.is_positive()) {
        return Err(Error::Invalid("맞출 금액은 0보다 커야 합니다.".to_string()));
    }
    let mut sorted = open.to_vec();
    sorted.sort_by_key(|open| (open.due, open.id));
    Ok(sorted)
}

/// `None` if nothing is left.
fn reduced(open: Open, by: Dec) -> Res<Option<Open>> {
    let amount = open.amount.sub(by)?;
    Ok(amount.is_positive().then_some(Open { amount, ..open }))
}
