//! The way through the work on the left.

use super::{TODAY, errors};
use crate::a2ui::{RailEntry, RailGroup, RailItem, RailLeaf, StageIcon};
use crate::ask::Ask;
use crate::place::Place;
use crate::views::{ListView, Views};
use crate::{list, news, report};
use mbase::{Error, Res};
use mkernel::{Access, Tx};

/// The stages that have something for this user, and below each its lists and reports.
pub fn items(ask: &Ask, tx: &mut Tx) -> Res<Vec<RailItem>> {
    let mut items = vec![RailItem {
        id: TODAY.to_string(),
        label: "오늘".to_string(),
        icon: StageIcon::Today,
        location: Place::Home.location(),
        count: news::count(ask, tx)?,
        ..RailItem::default()
    }];
    for stage in &ask.views.stages {
        let own = leaves(ask.views, tx, &stage.key)?;
        let mut first = own.first().map(|leaf| leaf.location.clone());
        let mut count = waiting(&own);
        let mut children: Vec<RailEntry> = own.into_iter().map(RailEntry::Leaf).collect();
        for group in &ask.views.stage_groups {
            if group.stage != stage.key {
                continue;
            }
            let leaves = leaves(ask.views, tx, &group.key)?;
            first = first.or_else(|| leaves.first().map(|leaf| leaf.location.clone()));
            let waits = waiting(&leaves);
            count = count.saturating_add(waits);
            if leaves.len() < 2 {
                children.extend(leaves.into_iter().map(RailEntry::Leaf));
                continue;
            }
            children.push(RailEntry::Group(RailGroup {
                id: group.key.clone(),
                label: group.label.clone(),
                children: leaves,
                count: waits,
            }));
        }
        let Some(location) = first else {
            continue;
        };
        items.push(RailItem {
            id: stage.key.clone(),
            label: stage.label.clone(),
            icon: stage.icon,
            location,
            count,
            children,
        });
    }
    Ok(items)
}

fn waiting(leaves: &[RailLeaf]) -> usize {
    let counts = leaves.iter().map(|leaf| leaf.count);
    counts.fold(0, |sum, count| sum.saturating_add(count))
}

/// The lists and reports that name this stage or this group of one.
fn leaves(views: &Views, tx: &mut Tx, stage: &str) -> Res<Vec<RailLeaf>> {
    let mut leaves = Vec::new();
    for view in views.lists.iter().filter(|view| view.stage == stage) {
        if !list::may_see(tx, view)? {
            continue;
        }
        let count = match &view.todo {
            Some(facet) if can_act(tx, view)? => matches(tx, view, facet)?,
            _ => 0,
        };
        leaves.push(RailLeaf {
            id: view.key.clone(),
            label: view.title.clone(),
            location: Place::list(&view.key).location(),
            count,
        });
    }
    for view in views.reports.iter().filter(|view| view.stage == stage) {
        if report::may_see(tx, view)? {
            leaves.push(RailLeaf {
                id: view.key.clone(),
                label: view.title.clone(),
                location: Place::report(&view.key).location(),
                count: 0,
            });
        }
    }
    Ok(leaves)
}

/// What somebody else has to do is no work of this user.
fn can_act(tx: &mut Tx, view: &ListView) -> Res<bool> {
    if tx.may(&view.model, Access::Update)? {
        return Ok(true);
    }
    for action in &view.bulk {
        if tx.may_use(&view.model, action)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// How many records of a list wait. A list that can't tell has no figure: neither the frame nor the work that a request
/// has just done may fail because of it.
fn matches(tx: &mut Tx, view: &ListView, facet: &String) -> Res<usize> {
    let count = tx.attempt(|tx| {
        let todo = list::facets::trusted(tx, view, std::slice::from_ref(facet))?;
        tx.count(&view.model, todo)
    });
    match count {
        Err(Error::Storage(text)) => Err(Error::Storage(text)),
        Err(error) => {
            errors::note(&error);
            Ok(0)
        }
        count => count,
    }
}
