use super::{Item, Order, Rule, Scope};
use crate::unit::reaches;
use mbase::{Dec, Res};
use std::cmp::Reverse;

/// The rule that applies, or `None` if the list has no say on the item.
pub(super) fn select<'a>(rules: &'a [Rule], item: &Item, order: &Order) -> Res<Option<&'a Rule>> {
    let mut fitting = Vec::new();
    for rule in rules {
        let Some(rank) = rank(rule, item) else {
            continue;
        };
        if fits(rule, item, order)? {
            fitting.push((rank, rule));
        }
    }
    let first = fitting.iter().min_by_key(|(rank, _)| *rank);
    Ok(first.map(|(_, rule)| *rule))
}

/// The lowest comes first. It has the scope's width and, before the id, how far above the item the category is.
type Rank = (u8, Reverse<Dec>, usize, Reverse<i64>);

/// `None` if the rule is not for the item.
fn rank(rule: &Rule, item: &Item) -> Option<Rank> {
    let mut distance: usize = 0;
    let width = match rule.scope {
        Scope::Variant(id) => (id == item.variant).then_some(0)?,
        Scope::Product(id) => (id == item.product).then_some(1)?,
        Scope::Category(id) => {
            distance = item
                .categories
                .iter()
                .position(|category| *category == id)?;
            2
        }
        Scope::All => 3,
    };
    Some((
        width,
        Reverse(rule.min_quantity),
        distance,
        Reverse(rule.id),
    ))
}

fn fits(rule: &Rule, item: &Item, order: &Order) -> Res<bool> {
    let started = rule.start.is_none_or(|start| start <= order.date);
    let ended = rule.end.is_some_and(|end| end < order.date);
    if !started || ended {
        return Ok(false);
    }
    if rule.unit.is_some_and(|unit| unit != order.unit.id) {
        return Ok(false);
    }
    if rule.min_quantity.is_zero() {
        return Ok(true);
    }
    match rule.unit {
        Some(_) => Ok(order.quantity >= rule.min_quantity),
        None => reaches(order.quantity, &order.unit, rule.min_quantity, &item.unit),
    }
}
