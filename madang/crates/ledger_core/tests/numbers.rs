//! The contracts of `src/lib.rt`, tried on small and on extreme numbers. The proofs are to cover all others.

use ledger_core::{allocate, is_balanced, next_number, split_half_up};

const MAX: u128 = u128::MAX;

#[test]
fn numbers_have_no_gap() {
    assert_eq!(next_number(0), Some(1));
    assert_eq!(next_number(u64::MAX - 1), Some(u64::MAX));
    assert_eq!(next_number(u64::MAX), None);
}

#[test]
fn balance_compares_the_sums() {
    assert_eq!(is_balanced(&[]), Some(true));
    assert_eq!(is_balanced(&[(110, 0), (0, 100), (0, 10)]), Some(true));
    assert_eq!(is_balanced(&[(110, 0), (0, 100), (0, 9)]), Some(false));
    assert_eq!(is_balanced(&[(MAX, MAX)]), Some(true));
    // The wrapped sums would be equal.
    assert_eq!(is_balanced(&[(MAX, 0), (1, 0)]), None);
    assert_eq!(is_balanced(&[(0, MAX), (0, 1)]), None);
}

#[test]
fn a_quotient_is_the_nearest_and_goes_up_from_a_half() {
    for per in 1..40 {
        for amount in 0..200 {
            let quotient = split_half_up(amount, per).unwrap();
            // 2 * amount / per lies in 2 * quotient - 1 ..< 2 * quotient + 1.
            assert!(2 * amount + per >= 2 * quotient * per, "{amount}/{per}");
            assert!(2 * amount < 2 * quotient * per + per, "{amount}/{per}");
        }
    }
    assert_eq!(split_half_up(5, 0), None);
    assert_eq!(split_half_up(MAX, 1), Some(MAX));
    assert_eq!(split_half_up(MAX, MAX), Some(1));
    // MAX is odd, so this is a half.
    assert_eq!(split_half_up(MAX, 2), Some(MAX / 2 + 1));
    assert_eq!(split_half_up(MAX / 2, MAX), Some(0));
    assert_eq!(split_half_up(MAX / 2 + 1, MAX), Some(1));
}

#[test]
fn parts_add_up_to_the_total() {
    let mut cases = 0;
    for total in 0..25 {
        for a in 0..7 {
            for b in 0..=a {
                for c in 0..=b {
                    let weights = [a, b, c];
                    let whole = a + b + c;
                    let parts = allocate(total, &weights);
                    if whole == 0 {
                        assert_eq!(parts, None);
                        continue;
                    }
                    let parts = parts.unwrap();
                    assert_eq!(parts.len(), 3);
                    assert_eq!(
                        parts.iter().sum::<u128>(),
                        total,
                        "{total} over {weights:?}"
                    );
                    for (part, weight) in parts.iter().zip(weights) {
                        // Less than one unit from the exact share.
                        let off = (part * whole).abs_diff(total * weight);
                        assert!(off < whole, "{total} over {weights:?}: {parts:?}");
                    }
                    cases += 1;
                }
            }
        }
    }
    assert!(cases > 2_000);
}

#[test]
fn an_earlier_part_is_rather_too_large() {
    assert_eq!(allocate(5, &[1, 1, 1]), Some(vec![2, 2, 1]));
    assert_eq!(allocate(2, &[50, 30, 20]), Some(vec![1, 1, 0]));
    assert_eq!(allocate(1, &[1, 1, 1]), Some(vec![1, 0, 0]));
    assert_eq!(
        allocate(100, &[1; 7]),
        Some(vec![15, 14, 14, 15, 14, 14, 14])
    );
}

#[test]
fn a_total_needs_a_weight_and_room() {
    assert_eq!(allocate(0, &[]), None);
    assert_eq!(allocate(1, &[]), None);
    assert_eq!(allocate(1, &[0, 0]), None);
    assert_eq!(allocate(MAX, &[1]), Some(vec![MAX]));
    assert_eq!(allocate(MAX / 2, &[1, 1]), Some(vec![MAX / 4 + 1, MAX / 4]));
    assert_eq!(allocate(MAX / 2 + 1, &[1, 1]), None);
    assert_eq!(allocate(1, &[MAX, 1]), None);
}

#[test]
fn a_weight_above_zero_is_enough() {
    for count in 1..60_usize {
        for total in 0..60 {
            assert!(
                allocate(total, &vec![1; count]).is_some(),
                "{total} over {count}"
            );
        }
    }
}
