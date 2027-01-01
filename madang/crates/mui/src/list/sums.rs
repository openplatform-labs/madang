//! Matches that are counted and added up, each currency on its own.

use crate::a2ui::Named;
use crate::extras;
use crate::format::{self, Sum};
use crate::list::key::label_or_empty;
use mbase::{Dec, Error, Res};
use mkernel::{Domain, Extra, Group, Tx, Value};
use std::collections::BTreeMap;

/// Stands for a sum that no number has room for. An amount with some digits too many must not close the list for everybody.
pub const TOO_LARGE: &str = "합계가 너무 큽니다";

/// The matches with one value of the field that they are grouped by.
#[derive(Debug, Clone, PartialEq)]
pub struct Bunch {
    pub key: Value,
    pub label: String,
    pub count: usize,
    /// By the path of the field that was added up.
    pub totals: Named<String>,
    /// Finds these records.
    pub domain: Domain,
}

/// The sums over all matches. The user has to see the paths.
pub fn totals(tx: &mut Tx, model: &str, matches: &Domain, paths: &[&str]) -> Res<Named<String>> {
    if paths.is_empty() {
        return Ok(Named::default());
    }
    let all = bunches(tx, model, matches, None, paths)?.into_iter().next();
    Ok(all.map(|all| all.totals).unwrap_or_default())
}

/// The matches by the values of `by`, in the order of these values. Without `by`, all of them are one bunch.
pub fn bunches(
    tx: &mut Tx,
    model: &str,
    matches: &Domain,
    by: Option<&str>,
    paths: &[&str],
) -> Res<Vec<Bunch>> {
    let mut found: Vec<Counted> = Vec::new();
    for (round, amounts) in by_currency(tx, model, paths)?.into_iter().enumerate() {
        let mut places: BTreeMap<Value, usize> = found
            .iter()
            .enumerate()
            .map(|(place, counted)| (counted.key.clone(), place))
            .collect();
        let mut ways: Vec<&str> = by.into_iter().collect();
        ways.extend(amounts.currency.as_deref());
        for (group, sums) in grouped(tx, model, matches, &ways, &amounts.paths)? {
            let mut keys = group.keys.into_iter();
            let key = by.and_then(|_| keys.next()).unwrap_or_default();
            let currency = keys.next().and_then(|key| key.as_ref_id());
            let place = *places.entry(key.clone()).or_insert_with(|| {
                found.push(Counted::new(key, by.and(group.labels.first())));
                found.len().saturating_sub(1)
            });
            let Some(counted) = found.get_mut(place) else {
                continue;
            };
            if round == 0 {
                counted.count = counted.count.saturating_add(group.count);
                counted.domains.push(group.domain);
            }
            for (path, value) in amounts.paths.iter().zip(sums) {
                let has_currency = !amounts.plain.contains(path);
                counted.add(path, value, currency.filter(|_| has_currency));
            }
        }
    }
    let mut bunches = Vec::new();
    for counted in found {
        bunches.push(counted.finish(tx, model, paths)?);
    }
    Ok(bunches)
}

/// The same by something that the company has added. Who works in two companies sees only the documents of the one that
/// it belongs to.
pub fn bunches_of_extra(
    tx: &mut Tx,
    model: &str,
    matches: &Domain,
    extra: &Extra,
    paths: &[&str],
) -> Res<Vec<Bunch>> {
    let mut found = Vec::new();
    for (key, label, test) in extras::parts(extra) {
        let domain = matches.clone().and(tx.extra_domain(model, extra, test)?);
        let all = bunches(tx, model, &domain, None, paths)?.into_iter().next();
        if let Some(all) = all.filter(|all| all.count > 0) {
            found.push(Bunch {
                key,
                label,
                domain,
                ..all
            });
        }
    }
    Ok(found)
}

/// The groups with the sum for each path, `None` if it is too large.
fn grouped(
    tx: &mut Tx,
    model: &str,
    matches: &Domain,
    ways: &[&str],
    paths: &[&str],
) -> Res<Vec<(Group, Vec<Option<Dec>>)>> {
    match tx.group(model, matches.clone(), ways, paths) {
        Err(Error::Overflow) => {}
        groups => {
            let with_sums = |group: Group| {
                let sums = group.sums.iter().map(|sum| Some(*sum)).collect();
                (group, sums)
            };
            return Ok(groups?.into_iter().map(with_sums).collect());
        }
    }
    let mut found: Vec<(Group, Vec<Option<Dec>>)> = Vec::new();
    for group in tx.group(model, matches.clone(), ways, &[])? {
        found.push((group, Vec::new()));
    }
    for path in paths {
        let alone = match tx.group(model, matches.clone(), ways, &[path]) {
            Err(Error::Overflow) => Vec::new(),
            groups => groups?,
        };
        // The same groups in the same order.
        let mut alone = alone.into_iter();
        for (_, sums) in &mut found {
            sums.push(alone.next().and_then(|group| group.sums.first().copied()));
        }
    }
    Ok(found)
}

struct Counted {
    key: Value,
    label: String,
    count: usize,
    domains: Vec<Domain>,
    sums: Vec<(String, Sum)>,
    too_large: Vec<String>,
}

impl Counted {
    fn new(key: Value, label: Option<&String>) -> Counted {
        Counted {
            key,
            label: label_or_empty(label.map_or("", |label| label.as_str())),
            count: 0,
            domains: Vec::new(),
            sums: Vec::new(),
            too_large: Vec::new(),
        }
    }

    fn add(&mut self, path: &str, value: Option<Dec>, currency: Option<i64>) {
        let Some(value) = value else {
            self.too_large.push(path.to_string());
            return;
        };
        let mut known = self.sums.iter_mut();
        match known.find(|(name, sum)| name == path && sum.currency == currency) {
            Some((_, sum)) => match sum.value.add(value) {
                Ok(value) => sum.value = value,
                Err(_) => self.too_large.push(path.to_string()),
            },
            None => self.sums.push((path.to_string(), Sum { value, currency })),
        }
    }

    fn finish(self, tx: &mut Tx, model: &str, paths: &[&str]) -> Res<Bunch> {
        let mut totals = Vec::new();
        for path in paths {
            if self.too_large.iter().any(|name| name == path) {
                totals.push((path.to_string(), TOO_LARGE.to_string()));
                continue;
            }
            let mut sums = Vec::new();
            for (name, sum) in &self.sums {
                if name == path {
                    sums.push(*sum);
                }
            }
            if sums.len() > 1 {
                // Records that have no amount at all.
                sums.retain(|sum| sum.currency.is_some() || !sum.value.is_zero());
            }
            let text = format::sums_text(tx, model, path, &sums)?;
            totals.push((path.to_string(), text));
        }
        Ok(Bunch {
            key: self.key,
            label: self.label,
            count: self.count,
            totals: Named(totals),
            domain: self
                .domains
                .into_iter()
                .fold(Domain::Nothing, |all, one| all.or(one)),
        })
    }
}

/// Paths that one search adds up.
#[derive(Default)]
struct Amounts<'p> {
    currency: Option<String>,
    paths: Vec<&'p str>,
    /// Those that are no amounts of money.
    plain: Vec<&'p str>,
}

/// The paths by the way to their currency. Other numbers go along with the first. Amounts whose currency the user can't
/// see can't be told apart, so they aren't added up.
fn by_currency<'p>(tx: &mut Tx, model: &str, paths: &[&'p str]) -> Res<Vec<Amounts<'p>>> {
    let mut plain = Vec::new();
    let mut parts: Vec<Amounts<'p>> = Vec::new();
    for path in paths {
        let currency = tx.registry().currency_path(model, path)?;
        let Some(way) = &currency else {
            plain.push(*path);
            continue;
        };
        if !tx.may_see(model, way)? {
            continue;
        }
        match parts.iter_mut().find(|part| part.currency == currency) {
            Some(part) => part.paths.push(path),
            None => parts.push(Amounts {
                currency,
                paths: vec![path],
                plain: Vec::new(),
            }),
        }
    }
    if parts.is_empty() {
        parts.push(Amounts::default());
    }
    if let Some(first) = parts.first_mut() {
        first.paths.extend(plain.iter());
        first.plain = plain;
    }
    Ok(parts)
}
