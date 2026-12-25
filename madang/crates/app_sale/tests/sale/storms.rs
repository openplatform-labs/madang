//! Several long random seasons. After every step, everything that `check::invariants` promises has to hold, and whatever
//! is refused has to be refused with words for the user.

use crate::setup::{Shop, check};
use crate::storm::{Storm, finish};
use mbase::{Error, Res};
use mkernel::*;
use std::collections::BTreeMap;

fn storm(seed: u64, steps: usize) -> Res<BTreeMap<&'static str, usize>> {
    let mut shop = Shop::new()?;
    let mut storm = Storm::begin(&mut shop, seed)?;
    let ann = storm.ann;
    let mut counts = BTreeMap::new();
    for number in 0..steps {
        let place = format!("seed {seed}, step {number}");
        let (name, billed) = match shop.db.run(&Ctx::user(ann), |tx| storm.step(tx)) {
            Ok(done) => (done.name, done.billed),
            // This one is for changes of a state that the rules don't know, which is never the user's mistake.
            Err(Error::Invalid(text)) if !text.contains("현재 상태") => ("refused", Vec::new()),
            Err(error) => return Err(Error::Bug(format!("{place}: {error:?}"))),
        };
        shop.db
            .run(&Ctx::system(), |tx| {
                check(tx)?;
                for id in &billed {
                    let gap = app_sale::check::gap(tx, *id)?;
                    if !gap.is_zero() {
                        return Err(Error::Bug(format!("order {id} is {gap} off")));
                    }
                }
                Ok(())
            })
            .map_err(|error| Error::Bug(format!("{place}, {name}: {error:?}")))?;
        let known: &mut usize = counts.entry(name).or_default();
        *known = known.saturating_add(1);
    }
    let products = storm.products.clone();
    let whole = shop
        .db
        .run(&Ctx::system(), |tx| finish(tx, &products))
        .map_err(|error| Error::Bug(format!("seed {seed}, end: {error:?}")))?;
    counts.insert("finished", whole);
    shop.end()?;
    Ok(counts)
}

/// Several of them, which together have to have done everything and not only been refused.
fn storms(seeds: std::ops::Range<u64>) -> Res<()> {
    let mut all: BTreeMap<&'static str, usize> = BTreeMap::new();
    for seed in seeds {
        for (name, count) in storm(seed, 400)? {
            let known = all.entry(name).or_default();
            *known = known.saturating_add(count);
        }
    }
    for name in [
        "quote",
        "confirm",
        "raise",
        "lower",
        "add line",
        "change product",
        "delete line",
        "change price",
        "ship",
        "ship and drop",
        "send back",
        "cancel transfer",
        "invoice",
        "invoice many",
        "invoice some",
        "deposit",
        "post",
        "cancel invoice",
        "refund",
        "unpost",
        "cancel",
        "serve",
        "finish",
        "reopen",
        "replan",
        "finished",
    ] {
        assert!(
            all.get(name).is_some_and(|count| *count > 0),
            "{name} never worked: {all:?}"
        );
    }
    Ok(())
}

#[test]
fn first_seasons() -> Res<()> {
    storms(1..5)
}

#[test]
fn second_seasons() -> Res<()> {
    storms(5..9)
}

#[test]
fn third_seasons() -> Res<()> {
    storms(9..13)
}
