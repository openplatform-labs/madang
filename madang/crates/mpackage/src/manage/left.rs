//! What a module leaves behind in the data, and what of it goes with the module.

use crate::read::{FieldDecl, KindDecl, Package};
use mbase::Res;
use mkernel::*;
use std::collections::BTreeSet;

/// What was made for the module at the first start: the record of each key, by model.
struct Seeds(Vec<(String, String, i64)>);

impl Seeds {
    fn of(tx: &mut Tx, package: &Package) -> Seeds {
        let seeds = package.seeds.iter().filter_map(|seed| {
            let key = format!("{}.{}", package.head.name, seed.name);
            let id = tx.xid(&key).ok()?;
            Some((key, seed.model.clone(), id))
        });
        let mut found: Vec<(String, String, i64)> = seeds.collect();
        for group in &package.groups {
            let key = format!("group/{}", group.code);
            if let Ok(id) = tx.xid(&key) {
                found.push((key, "res.groups".to_string(), id));
            }
        }
        Seeds(found)
    }

    fn has(&self, model: &str, id: i64) -> bool {
        self.0
            .iter()
            .any(|(_, of, seed)| of == model && *seed == id)
    }
}

/// One line for each kind of thing that would be lost with the module. Empty if it can go.
pub fn left(tx: &mut Tx, package: &Package) -> Res<Vec<String>> {
    tx.sudo(|tx| {
        let seeds = Seeds::of(tx, package);
        let mut found = Vec::new();
        for model in &package.models {
            if !tx.registry().has_model(&model.name) {
                continue;
            }
            let label = tx.registry().model(&model.name)?.label.clone();
            if model.is_new {
                let ids = count(tx, &model.name, Domain::All, &seeds)?;
                say(&mut found, &label, ids);
                let added = tx.count("ir.extra", field("model").eq(model.name.as_str()))?;
                say(&mut found, &format!("{label}에 더한 항목"), added);
                continue;
            }
            for one in &model.fields {
                if let Some(filled) = filled(one) {
                    let ids = count(tx, &model.name, filled, &seeds)?;
                    say(&mut found, &format!("{label}의 '{}'", one.label), ids);
                }
            }
            for option in &model.options {
                let is_used = field(&option.field).eq(option.key.as_str());
                let ids = count(tx, &model.name, is_used, &seeds)?;
                say(&mut found, &format!("'{}'인 {label}", option.label), ids);
            }
        }
        pointing(tx, package, &seeds, &mut found)?;
        Ok(found)
    })
}

fn say(found: &mut Vec<String>, what: &str, count: usize) {
    if count > 0 {
        found.push(format!("{what} {count}건"));
    }
}

/// Also those that are stored away.
fn count(tx: &mut Tx, model: &str, domain: Domain, seeds: &Seeds) -> Res<usize> {
    let ids = tx.page(model, &Query::new(domain).archived())?;
    Ok(ids.iter().filter(|id| !seeds.has(model, **id)).count())
}

/// What the start would miss if the field were gone, see `mkernel`. `None` for a field that keeps nothing itself.
fn filled(decl: &FieldDecl) -> Option<Domain> {
    let path = field(&decl.name);
    Some(match decl.kind {
        KindDecl::Lines(..) => return None,
        KindDecl::YesNo => path.eq(true),
        KindDecl::Integer | KindDecl::Number(_) | KindDecl::Money(_) => {
            field(&decl.name).is_set().and(path.ne(0))
        }
        _ => path.is_set(),
    })
}

/// Documents that point to what the module has made, such as a transfer to its location. Who is in its groups doesn't
/// count: that ends with them.
fn pointing(tx: &mut Tx, package: &Package, seeds: &Seeds, found: &mut Vec<String>) -> Res<()> {
    let own: BTreeSet<&str> = package
        .models
        .iter()
        .filter(|model| model.is_new)
        .map(|model| model.name.as_str())
        .collect();
    let targets: BTreeSet<&str> = seeds.0.iter().map(|(_, model, _)| model.as_str()).collect();
    let mut links = Vec::new();
    for model in tx.registry().models() {
        if own.contains(model.name.as_str()) {
            continue;
        }
        for link in tx.registry().fields(&model.name)? {
            let (Kind::One { to } | Kind::Links { to }) = &link.kind else {
                continue;
            };
            let is_right = to == "res.groups"
                && ["res.users", "res.groups", "ir.access"].contains(&model.name.as_str());
            if targets.contains(to.as_str()) && link.stored && !link.is_computed() && !is_right {
                links.push((
                    model.name.clone(),
                    model.label.clone(),
                    link.name.clone(),
                    link.label.clone(),
                    to.clone(),
                ));
            }
        }
    }
    for (model, label, link, link_label, to) in links {
        let ids: Vec<i64> = seeds
            .0
            .iter()
            .filter(|(_, model, _)| *model == to)
            .map(|(_, _, id)| *id)
            .collect();
        let count = count(tx, &model, field(&link).is_in(ids), seeds)?;
        let what = format!("이 모듈의 처음 자료를 '{link_label}'에 쓰는 {label}");
        say(found, &what, count);
    }
    Ok(())
}

/// Deletes what the program has made for the module. Nothing else is left by then.
pub(super) fn sweep(tx: &mut Tx, package: &Package) -> Res<()> {
    tx.sudo(|tx| {
        let Seeds(seeds) = Seeds::of(tx, package);
        // They can only be deleted once they have lost their names. The later ones may point to the earlier ones.
        for (key, model, id) in seeds.into_iter().rev() {
            forget(tx, &key)?;
            let rights = tx.search("ir.access", field("group_id").eq(id))?;
            if model == "res.groups" {
                tx.delete("ir.access", &rights)?;
            }
            tx.delete(&model, &[id])?;
        }
        for model in &package.models {
            for one in &model.fields {
                let code = format!("{}.{}", model.name, one.name);
                let key = format!("sequence/{code}");
                if !one.number.is_empty()
                    && let Ok(id) = tx.xid(&key)
                {
                    forget(tx, &key)?;
                    tx.delete("ir.sequence", &[id])?;
                }
            }
            if model.is_new {
                let rights = tx.search("ir.access", field("model").eq(model.name.as_str()))?;
                tx.delete("ir.access", &rights)?;
            }
        }
        Ok(())
    })
}

fn forget(tx: &mut Tx, key: &str) -> Res<()> {
    let names = tx.search("ir.xid", field("name").eq(key))?;
    tx.delete("ir.xid", &names)
}
