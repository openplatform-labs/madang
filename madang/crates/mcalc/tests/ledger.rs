use mbase::{Dec, Error};
use mcalc::ledger::{Document, State, check_balanced, check_move, code, from_code, next_number};

#[cfg(test)]
fn lines(amounts: &[(&str, &str)]) -> Vec<(Dec, Dec)> {
    let dec = |text: &str| Dec::parse(text).unwrap();
    let pairs = amounts
        .iter()
        .map(|(debit, credit)| (dec(debit), dec(credit)));
    pairs.collect()
}

#[test]
fn an_entry_must_balance() {
    let sale = lines(&[("36.41", "0"), ("0", "30.09"), ("0", "6.32")]);
    assert_eq!(check_balanced(&sale), Ok(()));
    let off = lines(&[("36.41", "0"), ("0", "30.09"), ("0", "6.319999")]);
    assert!(matches!(check_balanced(&off), Err(Error::Invalid(_))));
    let negative = lines(&[("-1", "0"), ("0", "-1")]);
    assert!(matches!(check_balanced(&negative), Err(Error::Invalid(_))));
}

#[test]
fn numbers_go_up_by_one() {
    assert_eq!([next_number(0), next_number(41)], [Ok(1), Ok(42)]);
    assert_eq!(next_number(i64::MAX), Err(Error::Overflow));
    assert!(matches!(next_number(-1), Err(Error::Invalid(_))));
}

#[test]
fn a_refused_move_is_an_error() {
    let entry = Document::Entry;
    assert_eq!(check_move(entry, State::Draft, State::Posted), Ok(()));
    let result = check_move(entry, State::Posted, State::Cancelled);
    assert!(matches!(result, Err(Error::Invalid(_))));
}

#[test]
fn codes_lead_back_to_their_state() {
    let codes = [
        "draft",
        "sent",
        "to_approve",
        "confirmed",
        "waiting",
        "partial",
        "ready",
        "done",
        "posted",
        "open",
        "won",
        "lost",
        "cancelled",
    ];
    for text in codes {
        assert_eq!(from_code(text).map(code), Some(text));
    }
    assert_eq!(from_code("Draft"), None);
}
