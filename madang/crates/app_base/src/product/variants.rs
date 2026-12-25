//! Keeps the products of a template in step with its options.

use super::combine::{Combination, combine, has_excluded};
use super::{EXCLUSION, MODEL, OPTION, TEMPLATE};
use crate::refuse;
use mbase::Res;
use mkernel::*;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.extend(TEMPLATE)
        .field(
            "plan",
            text("조합 계획")
                .compute(
                    plan,
                    &[
                        "option_ids.active",
                        "option_ids.attribute_id.makes_variants",
                        "exclusion_ids.first_id",
                        "exclusion_ids.second_id",
                    ],
                )
                .stored(),
        )
        .on_create(sync_all)
        .on_change(&["plan"], sync_all)
        .done()?;
    b.extend(MODEL)
        .field(
            "combination",
            text("조합").compute(combination, &["option_ids"]).stored(),
        )
        .unique_when(
            &["template_id", "combination"],
            field("active").eq(true),
            "같은 옵션의 상품이 이미 있습니다.",
        )
        .constraint(&["active", "option_ids", "template_id.plan"], check_options)
        .done()
}

/// What the products of a template have to be.
struct Plan {
    /// The options on offer, by attribute.
    groups: BTreeMap<i64, Vec<i64>>,
    excluded: Vec<(i64, i64)>,
}

impl Plan {
    fn read(tx: &mut Tx, template: i64) -> Res<Plan> {
        let mut groups: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
        for option in tx.links(TEMPLATE, template, "option_ids")? {
            let makes_variants = tx.flag(OPTION, option, "attribute_id.makes_variants")?;
            if makes_variants
                && tx.flag(OPTION, option, "active")?
                && let Some(attribute) = tx.link(OPTION, option, "attribute_id")?
            {
                groups.entry(attribute).or_default().push(option);
            }
        }
        let mut excluded = Vec::new();
        for pair in tx.links(TEMPLATE, template, "exclusion_ids")? {
            let first = tx.link(EXCLUSION, pair, "first_id")?;
            let second = tx.link(EXCLUSION, pair, "second_id")?;
            excluded.extend(first.zip(second));
        }
        Ok(Plan { groups, excluded })
    }

    /// Exactly one option of each attribute, and no pair that doesn't go together.
    fn fits(&self, options: &Combination) -> bool {
        let one_of_each = self
            .groups
            .values()
            .all(|group| group.iter().filter(|it| options.contains(*it)).count() == 1);
        one_of_each && options.len() == self.groups.len() && !has_excluded(options, &self.excluded)
    }

    /// An attribute with one value says nothing new about a product, so an existing one simply gets it.
    fn completed(&self, options: &Combination) -> Combination {
        let mut options = options.clone();
        for group in self.groups.values() {
            if let [only] = group.as_slice() {
                options.insert(*only);
            }
        }
        options
    }
}

/// As text, since only a stored field tells when it has changed.
fn plan(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let plan = Plan::read(tx, *id)?;
        let mut parts = Vec::new();
        for (attribute, options) in &plan.groups {
            parts.push(format!("{attribute}:{}", joined(options.iter())));
        }
        for (first, second) in &plan.excluded {
            parts.push(format!("{first}-{second}"));
        }
        tx.assign(TEMPLATE, *id, "plan", parts.join(" "))?;
    }
    Ok(())
}

fn joined<'a, I: Iterator<Item = &'a i64>>(ids: I) -> String {
    let texts: Vec<String> = ids.map(|id| id.to_string()).collect();
    texts.join(",")
}

fn combination(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let options: Combination = tx.links(MODEL, *id, "option_ids")?.into_iter().collect();
        // An empty text would be left out of the check for doubles.
        let key = match options.is_empty() {
            true => "-".to_string(),
            false => joined(options.iter()),
        };
        tx.assign(MODEL, *id, "combination", key)?;
    }
    Ok(())
}

fn check_options(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let mut plans: BTreeMap<i64, Plan> = BTreeMap::new();
    for id in ids {
        let Some(template) = tx.link(MODEL, *id, "template_id")? else {
            continue;
        };
        if !tx.flag(MODEL, *id, "active")? {
            continue;
        }
        let plan = match plans.remove(&template) {
            Some(plan) => plan,
            None => Plan::read(tx, template)?,
        };
        let options = tx.links(MODEL, *id, "option_ids")?.into_iter().collect();
        let fits = plan.fits(&options);
        plans.insert(template, plan);
        if !fits {
            return Err(refuse(
                "지금 옵션과 맞지 않는 상품입니다. 공통 정보에서 옵션을 확인해 주십시오.",
            ));
        }
    }
    Ok(())
}

fn sync_all(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.flag(TEMPLATE, *id, "active")? {
            sync(tx, *id)?;
        }
    }
    Ok(())
}

/// Makes the products that are missing, and takes away those that don't fit any more: they are deleted, or archived if
/// something refers to them.
pub(super) fn sync(tx: &mut Tx, template: i64) -> Res<()> {
    // The first value of a computed field is no change. It has to be there before the next option comes.
    tx.text(TEMPLATE, template, "plan")?;
    let plan = Plan::read(tx, template)?;
    let groups: Vec<Vec<i64>> = plan.groups.values().cloned().collect();
    let mut missing: BTreeSet<Combination> =
        combine(&groups, &plan.excluded)?.into_iter().collect();
    let mut left = Vec::new();
    for (variant, own) in variants_of(tx, template, &plan)? {
        let full = plan.completed(&own);
        if missing.remove(&full) {
            keep(tx, variant, &own, &full)?;
        } else {
            left.push((variant, own));
        }
    }
    let mut old = Vec::new();
    for (variant, own) in left {
        // A new product that just got its options becomes the first of them.
        if own.is_empty()
            && is_free(tx, variant)?
            && let Some(first) = missing.pop_first()
        {
            keep(tx, variant, &own, &first)?;
        } else {
            old.push(variant);
        }
    }
    let mut rows = Vec::new();
    for options in missing {
        let options: Vec<i64> = options.into_iter().collect();
        rows.push(vals! { "template_id" => template, "option_ids" => options });
    }
    tx.create_many(MODEL, rows)?;
    for variant in old {
        if tx.attempt(|tx| tx.delete(MODEL, &[variant])).is_err() {
            tx.set(MODEL, variant, "active", false)?;
        }
    }
    Ok(())
}

/// The products with their options, those in use first. An option that all have in common, and whose attribute the
/// template has given up, is taken off them.
fn variants_of(tx: &mut Tx, template: i64, plan: &Plan) -> Res<Vec<(i64, Combination)>> {
    let mut variants = Vec::new();
    let mut used: BTreeMap<i64, BTreeSet<i64>> = BTreeMap::new();
    for variant in tx.links(TEMPLATE, template, "variant_ids")? {
        let options: Combination = tx
            .links(MODEL, variant, "option_ids")?
            .into_iter()
            .collect();
        for option in &options {
            if let Some(attribute) = tx.link(OPTION, *option, "attribute_id")? {
                used.entry(attribute).or_default().insert(*option);
            }
        }
        variants.push((variant, options));
    }
    for (attribute, options) in used {
        let Some(option) = options.first().copied() else {
            continue;
        };
        let in_all = options.len() == 1 && variants.iter().all(|(_, own)| own.contains(&option));
        if in_all && !plan.groups.contains_key(&attribute) {
            for (variant, own) in &mut variants {
                own.remove(&option);
                let rest: Vec<i64> = own.iter().copied().collect();
                tx.set(MODEL, *variant, "option_ids", rest)?;
            }
        }
    }
    let mut in_use = Vec::new();
    let mut archived = Vec::new();
    for (variant, own) in variants {
        match tx.flag(MODEL, variant, "active")? {
            true => in_use.push((variant, own)),
            false => archived.push((variant, own)),
        }
    }
    in_use.extend(archived);
    Ok(in_use)
}

/// `full` has all that the product has, and maybe more.
fn keep(tx: &mut Tx, variant: i64, own: &Combination, full: &Combination) -> Res<()> {
    if own.len() != full.len() {
        let options: Vec<i64> = full.iter().copied().collect();
        tx.set(MODEL, variant, "option_ids", options)?;
    }
    if !tx.flag(MODEL, variant, "active")? {
        tx.set(MODEL, variant, "active", true)?;
    }
    Ok(())
}

/// Nothing refers to the product yet, so it may still become another one.
fn is_free(tx: &mut Tx, variant: i64) -> Res<bool> {
    let before = tx.savepoint();
    let is_free = tx.delete(MODEL, &[variant]).is_ok();
    tx.rollback_to(before)?;
    Ok(is_free)
}
