use crate::refuse;
use mbase::Res;
use std::collections::BTreeSet;

/// More would hardly be meant, and the lists couldn't show them.
pub(super) const MOST: usize = 1000;

pub(super) type Combination = BTreeSet<i64>;

/// One option from each group, in every way that has no excluded pair. Without groups that is one empty combination.
pub(super) fn combine(groups: &[Vec<i64>], excluded: &[(i64, i64)]) -> Res<Vec<Combination>> {
    let mut found = vec![Combination::new()];
    for group in groups {
        let mut longer = Vec::new();
        for start in &found {
            for option in group {
                let mut next = start.clone();
                next.insert(*option);
                if !has_excluded(&next, excluded) {
                    longer.push(next);
                }
            }
            if longer.len() > MOST {
                return Err(refuse(
                    "옵션의 조합이 1,000개를 넘습니다. 옵션을 줄이거나 상품을 나눠 주십시오.",
                ));
            }
        }
        found = longer;
    }
    if found.is_empty() {
        return Err(refuse(
            "만들 수 있는 조합이 하나도 없습니다. 만들지 않는 조합을 줄여 주십시오.",
        ));
    }
    Ok(found)
}

pub(super) fn has_excluded(combination: &Combination, excluded: &[(i64, i64)]) -> bool {
    excluded
        .iter()
        .any(|(first, second)| combination.contains(first) && combination.contains(second))
}
