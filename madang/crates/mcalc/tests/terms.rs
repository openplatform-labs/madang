//! Payment terms, with the examples of docs/analysis/account.md 6.

use mbase::{Date, Dec, Error};
use mcalc::terms::{Due, Portion, Term, check, installments};

#[cfg(test)]
fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

#[cfg(test)]
fn date(text: &str) -> Date {
    Date::parse(text).unwrap()
}

#[cfg(test)]
fn percent(value: &str, due: Due) -> Term {
    Term {
        portion: Portion::Percent(dec(value)),
        due,
    }
}

#[cfg(test)]
fn fixed(value: &str) -> Term {
    Term {
        portion: Portion::Fixed(dec(value)),
        due: Due::Days(0),
    }
}

#[cfg(test)]
fn amounts(terms: &[Term], total: &str, step: &str) -> Vec<String> {
    let list = installments(terms, dec(total), date("2026-01-31"), dec(step)).unwrap();
    list.iter().map(|part| part.amount.to_string()).collect()
}

#[test]
fn due_dates() {
    let cases = [
        (Due::Days(30), "2026-01-31", "2026-03-02"),
        (Due::MonthEnd(10), "2026-01-31", "2026-02-10"),
        (Due::NextMonthEnd(0), "2026-01-31", "2026-02-28"),
        (
            Due::DayOfNextMonth { days: 30, day: 10 },
            "2026-01-31",
            "2026-04-10",
        ),
        (
            Due::DayOfNextMonth { days: 30, day: 0 },
            "2026-01-31",
            "2026-03-31",
        ),
        (
            Due::DayOfNextMonth { days: 0, day: 31 },
            "2026-01-15",
            "2026-02-28",
        ),
        (
            Due::DayOfNextMonth { days: 0, day: 10 },
            "2026-12-24",
            "2027-01-10",
        ),
        (Due::NextMonthEnd(0), "2027-12-31", "2028-01-31"),
        (Due::MonthEnd(0), "2028-02-01", "2028-02-29"),
        (Due::NextMonthEnd(0), "2028-01-31", "2028-02-29"),
        (Due::NextMonthEnd(0), "2100-01-31", "2100-02-28"),
        (
            Due::DayOfNextMonth { days: 0, day: 30 },
            "2028-01-31",
            "2028-02-29",
        ),
    ];
    for (due, from, expected) in cases {
        assert_eq!(due.date(date(from)), Ok(date(expected)), "{due:?} {from}");
    }
}

#[test]
fn the_last_installment_takes_the_rest() {
    let later = Due::Days(30);
    let split = [percent("30", Due::Days(0)), percent("70", later)];
    assert_eq!(amounts(&split, "1000.01", "0.01"), ["300", "700.01"]);
    let list = installments(&split, dec("1000.01"), date("2026-01-31"), dec("0.01")).unwrap();
    assert_eq!(list[1].due, date("2026-03-02"));

    let thirds = [
        percent("33.333333", later),
        percent("33.333333", later),
        percent("33.333334", later),
    ];
    assert_eq!(amounts(&thirds, "100", "0.01"), ["33.33", "33.33", "33.34"]);
    assert_eq!(amounts(&thirds, "-100", "1"), ["-33", "-33", "-34"]);
    assert_eq!(
        amounts(&[fixed("100"), percent("100", later)], "550", "0.01"),
        ["100", "450"]
    );
}

#[test]
fn an_installment_never_asks_for_more_than_is_left() {
    let terms = [fixed("100"), fixed("100"), percent("100", Due::Days(30))];
    assert_eq!(amounts(&terms, "150", "1"), ["100", "50", "0"]);
    assert_eq!(amounts(&terms, "-150", "1"), ["-100", "-50", "0"]);
    assert_eq!(amounts(&terms, "0", "1"), ["0", "0", "0"]);
    // Also when the first one already takes everything.
    assert_eq!(amounts(&terms, "50", "1"), ["50", "0", "0"]);
    assert_eq!(amounts(&terms, "-50", "1"), ["-50", "0", "0"]);
    let halves = [
        fixed("100"),
        percent("50", Due::Days(0)),
        percent("50", Due::Days(30)),
    ];
    assert_eq!(amounts(&halves, "-100", "1"), ["-100", "0", "0"]);
    // Nor for more than its own share, when that rounds to nothing.
    let two = [percent("40", Due::Days(0)), percent("60", Due::Days(30))];
    assert_eq!(amounts(&two, "1", "1"), ["0", "1"]);
    assert_eq!(amounts(&two, "-1", "1"), ["0", "-1"]);
}

#[test]
fn a_refund_has_the_installments_of_the_invoice() {
    let now = Due::Days(0);
    let terms = [
        percent("33.33", now),
        fixed("24.5"),
        percent("16.67", now),
        fixed("7"),
        percent("50", now),
    ];
    for cents in 0..2_000 {
        let total = dec(&format!("{}.{:02}", cents / 10, cents % 10 * 7));
        let from = date("2028-02-29");
        let list = installments(&terms, total, from, dec("0.01")).unwrap();
        let refund = installments(&terms, total.neg().unwrap(), from, dec("0.01")).unwrap();
        let mut left = total;
        for (part, back) in list.iter().zip(&refund) {
            assert_eq!(part.amount.neg(), Ok(back.amount), "{total}");
            assert!(!part.amount.is_negative(), "{total}");
            left = left.sub(part.amount).unwrap();
        }
        assert_eq!(left, Dec::ZERO, "{total}");
    }
}

#[test]
fn terms_must_cover_everything() {
    let now = Due::Days(0);
    let refused = [
        vec![],
        vec![fixed("100")],
        vec![percent("30", now), percent("60", now)],
        vec![percent("130", now), percent("-30", now)],
        vec![fixed("-1"), percent("100", now)],
    ];
    for terms in refused {
        assert!(matches!(check(&terms), Err(Error::Invalid(_))), "{terms:?}");
    }
}
