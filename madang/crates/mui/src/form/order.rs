//! The numbers that keep lines in their order.

use std::collections::BTreeMap;

/// The lines that need another number so that they stay in the order of `rows`. `known` has the numbers that they have.
/// Moving a line shifts the numbers of those between its old and its new place, and new lines at the end only get
/// theirs.
pub fn numbers(known: &[(String, i64)], rows: &[String]) -> Vec<(String, i64)> {
    let old: BTreeMap<&str, i64> = known
        .iter()
        .map(|(row, number)| (row.as_str(), *number))
        .collect();
    let mut next = old.values().copied().max().unwrap_or(0);
    let mut added = |_: &String| {
        next = next.saturating_add(1);
        next
    };
    let is_known = |row: &&String| old.contains_key(row.as_str());
    let kept: Vec<&String> = rows.iter().filter(is_known).collect();
    let before = known.iter().filter(|(row, _)| rows.contains(row));
    let is_same = kept.iter().copied().eq(before.map(|(row, _)| row));
    let is_added_last = rows.iter().skip_while(is_known).all(|row| !is_known(&row));
    if is_same && is_added_last {
        let new = rows.iter().filter(|row| !is_known(row));
        return new.map(|row| (row.clone(), added(row))).collect();
    }
    let mut numbers: Vec<i64> = rows
        .iter()
        .map(|row| match old.get(row.as_str()) {
            Some(number) => *number,
            None => added(row),
        })
        .collect();
    numbers.sort();
    let mut last = None;
    let mut out = Vec::new();
    for (row, number) in rows.iter().zip(numbers) {
        // Equal numbers would leave the order to the ids.
        let number = last.map_or(number, |last: i64| number.max(last.saturating_add(1)));
        last = Some(number);
        if old.get(row.as_str()) != Some(&number) {
            out.push((row.clone(), number));
        }
    }
    out
}
