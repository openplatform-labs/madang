//! Matching, payment states and ageing, with the examples of docs/analysis/account.md 8.

use mbase::{Date, Dec, Error};
use mcalc::ageing::{Ageing, Bucket, bucket};
use mcalc::payment::{MatchedWith, Open, PaymentState, pair_up, residual, state};

#[cfg(test)]
fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

#[cfg(test)]
fn date(text: &str) -> Date {
    Date::parse(text).unwrap()
}

#[cfg(test)]
fn open(id: i64, due: &str, amount: &str) -> Open {
    Open {
        id,
        due: date(due),
        amount: dec(amount),
    }
}

#[cfg(test)]
fn pairs(debits: &[Open], credits: &[Open]) -> Vec<String> {
    let matches = pair_up(debits, credits).unwrap();
    let show =
        |each: &mcalc::payment::Match| format!("{}-{} {}", each.debit, each.credit, each.amount);
    matches.iter().map(show).collect()
}

#[test]
fn the_earliest_due_is_settled_first() {
    let invoice = open(1, "2026-02-01", "121");
    let payment = open(9, "2026-02-10", "50");
    assert_eq!(pairs(&[invoice], &[payment]), ["1-9 50"]);

    let invoices = [
        open(3, "2026-03-01", "40"),
        open(2, "2026-02-01", "60"),
        open(1, "2026-03-01", "10"),
    ];
    let payments = [open(8, "2026-03-05", "70"), open(7, "2026-03-04", "20")];
    assert_eq!(
        pairs(&invoices, &payments),
        ["2-7 20", "2-8 40", "1-8 10", "3-8 20"]
    );
    assert_eq!(pairs(&invoices, &[]), Vec::<String>::new());

    let nothing = [open(1, "2026-02-01", "0")];
    assert!(matches!(
        pair_up(&nothing, &nothing),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn a_residual_is_never_below_zero() {
    assert_eq!(residual(dec("121"), &[dec("50"), dec("21")]), Ok(dec("50")));
    assert_eq!(residual(dec("121"), &[dec("121")]), Ok(Dec::ZERO));
    for matched in [dec("121.01"), Dec::ZERO, dec("-1")] {
        let result = residual(dec("121"), &[matched]);
        assert!(matches!(result, Err(Error::Invalid(_))), "{matched}");
    }
}

#[test]
fn payment_states() {
    use MatchedWith::{Other, Payment, Refund};
    let left = Dec::ONE;
    let cases: [(Dec, &[MatchedWith], PaymentState); 8] = [
        (left, &[], PaymentState::NotPaid),
        (left, &[Payment], PaymentState::Partial),
        (left, &[Refund], PaymentState::Partial),
        (Dec::ZERO, &[Payment], PaymentState::Paid),
        (Dec::ZERO, &[Refund, Payment], PaymentState::Paid),
        (Dec::ZERO, &[Refund, Refund], PaymentState::Reversed),
        (Dec::ZERO, &[Refund, Other], PaymentState::Paid),
        (Dec::ZERO, &[], PaymentState::Paid),
    ];
    for (residual, matches, expected) in cases {
        assert_eq!(state(residual, matches), expected, "{residual} {matches:?}");
    }
}

#[test]
fn buckets_end_on_their_last_day() {
    let due = date("2026-01-01");
    let cases = [
        (-5, Bucket::NotDue),
        (0, Bucket::NotDue),
        (1, Bucket::UpTo30),
        (30, Bucket::UpTo30),
        (31, Bucket::UpTo60),
        (60, Bucket::UpTo60),
        (61, Bucket::UpTo90),
        (90, Bucket::UpTo90),
        (91, Bucket::UpTo120),
        (120, Bucket::UpTo120),
        (121, Bucket::Older),
    ];
    for (days, expected) in cases {
        assert_eq!(bucket(due, due.add_days(days).unwrap()), expected, "{days}");
    }
}

#[test]
fn an_ageing_row_adds_up() {
    let on = date("2026-03-31");
    let mut row = Ageing::default();
    row.add(date("2026-03-15"), dec("96.80"), on).unwrap();
    row.add(date("2026-01-05"), dec("20.41"), on).unwrap();
    row.add(date("2026-01-05"), dec("-4"), on).unwrap();
    let expected = Ageing {
        up_to_30: dec("96.80"),
        up_to_90: dec("16.41"),
        total: dec("113.21"),
        ..Ageing::default()
    };
    assert_eq!(row, expected);
}
