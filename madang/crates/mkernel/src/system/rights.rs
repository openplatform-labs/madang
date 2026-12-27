//! Groups and rules as the modules declare them now, beside what an administrator has made of them.

use crate::Value;
use crate::def::rules::{Access, RuleSpec};
use crate::domain::{Domain, field};
use crate::tx::{Note, Tx};
use crate::vals;
use mbase::Res;
use mbase::crypto::{sha256, to_hex};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn group_key(code: &str) -> String {
    format!("group/{code}")
}

/// The setting with the groups that a module has put into this one, so that they can be told from those of an
/// administrator.
fn includes(code: &str) -> String {
    format!("includes/{code}")
}

/// Groups that an administrator has added to a declared one stay.
pub(super) fn sync_groups(tx: &mut Tx, news: &mut Vec<Note>) -> Res<()> {
    for group in &tx.registry().groups {
        let (code, name) = (group.code.as_str(), group.label.as_str());
        let id = tx.seed(
            &group_key(code),
            "res.groups",
            vals! { "code" => code, "name" => name },
        )?;
        let mut implied = tx.links("res.groups", id, "implied_ids")?;
        let mut declared = Vec::new();
        for code in &group.implies {
            declared.push(tx.xid(&group_key(code))?);
        }
        let noted = tx.setting(&includes(code))?;
        for before in noted.iter().flat_map(|codes| codes.split(',')) {
            if group.implies.iter().any(|now| now == before) {
                continue;
            }
            if let Ok(gone) = tx.xid(&group_key(before)) {
                implied.retain(|known| *known != gone);
                news.push(Note::from(format!(
                    "그룹 {code}에서 {before}을(를) 뺐습니다. 새 버전에 없습니다."
                )));
            }
        }
        if noted.is_none() {
            for other in implied.iter().filter(|it| !declared.contains(it)) {
                let other = tx.text("res.groups", *other, "code")?;
                news.push(Note::from(format!(
                    "직접 고칠 것: 그룹 {code}에 {other}이(가) 들어 있습니다. 관리자가 넣은 것이 아니면 빼십시오."
                )));
            }
        }
        implied.extend(declared);
        tx.write(
            "res.groups",
            &[id],
            vals! { "name" => name, "implied_ids" => implied },
        )?;
        let now = group.implies.join(",");
        if noted.as_ref() != Some(&now) {
            tx.set_setting(&includes(code), &now)?;
        }
    }
    for noted in tx.search("ir.setting", field("key").starts_with("includes/"))? {
        let key = tx.text("ir.setting", noted, "key")?;
        let code = key.strip_prefix("includes/").unwrap_or_default();
        if tx.xid(&group_key(code)).is_err() {
            tx.delete("ir.setting", &[noted])?;
        }
    }
    Ok(())
}

/// A declared rule from the last start.
struct Old {
    key: String,
    letters: String,
    terms: String,
    active: bool,
}

/// Of the condition, only to see whether it is still the same.
fn terms(domain: &Domain) -> String {
    to_hex(&sha256(format!("{domain:?}").as_bytes()))
}

fn letters(rule: &RuleSpec) -> String {
    let mut found = String::new();
    for access in Access::ALL {
        if rule.letters.contains(access.letter()) {
            found.push(access.letter());
        }
    }
    found
}

/// An administrator may switch a declared rule off, and that stays too, also when a new version changes the rule. If in
/// doubt, less is allowed: a changed rule of a group stays off as long as another one for the same is off, and one that
/// limits everybody comes on again.
pub(super) fn sync_rules(tx: &mut Tx, news: &mut Vec<Note>) -> Res<()> {
    let every = Domain::Or(vec![field("active").eq(true), field("active").eq(false)]);
    let (mut known, mut off) = (BTreeMap::new(), BTreeSet::new());
    let mut before: BTreeMap<(String, Option<i64>), Vec<Old>> = BTreeMap::new();
    for rule in tx.search("ir.access", every)? {
        let key = tx.text("ir.access", rule, "key")?;
        known.insert(key.clone(), rule);
        if !tx.flag("ir.access", rule, "declared")? {
            continue;
        }
        let mut letters = String::new();
        for access in Access::ALL {
            if tx.flag("ir.access", rule, access.column())? {
                letters.push(access.letter());
            }
        }
        let model = tx.text("ir.access", rule, "model")?;
        let group = tx.link("ir.access", rule, "group_id")?;
        let old = Old {
            key,
            letters,
            terms: tx.text("ir.access", rule, "terms")?,
            active: tx.flag("ir.access", rule, "active")?,
        };
        if !old.active {
            off.insert(old.key.clone());
        }
        before.entry((model, group)).or_default().push(old);
    }
    for (key, rule) in &tx.registry().rules {
        let group = match &rule.group {
            Some(group) => Some(tx.xid(&group_key(group))?),
            None => None,
        };
        let (letters, terms) = (letters(rule), terms(&rule.domain));
        let old = before.get(&(rule.model.clone(), group));
        let old = old.map_or(&[][..], |old| old.as_slice());
        let is_same = |old: &&Old| {
            old.letters == letters
                && (old.terms == terms || (old.terms.is_empty() && old.key == *key))
        };
        let same = old
            .iter()
            .filter(is_same)
            .find(|old| old.key == *key)
            .or_else(|| old.iter().find(is_same));
        let active = match same {
            Some(same) => same.active,
            // He may also have given a rule to another group before he switched it off.
            None if old.iter().all(|old| old.active) && !off.contains(key) => true,
            None if group.is_some() => {
                news.push(Note::from(format!(
                    "권한 {key}은(는) 꺼 둔 채로 둡니다. 관리자가 끈 권한이 새 버전에서 바뀌었습니다."
                )));
                false
            }
            None => {
                news.push(Note::from(format!(
                    "제한 {key}을(를) 켭니다. 관리자가 끈 제한이 새 버전에서 바뀌었습니다."
                )));
                true
            }
        };
        let mut vals = vals! {
            "key" => key.as_str(),
            "model" => rule.model.as_str(),
            "declared" => true,
            "terms" => terms,
            "active" => active,
        };
        vals.put("group_id", group.map_or(Value::Null, Value::Int));
        for access in Access::ALL {
            vals.put(access.column(), rule.letters.contains(access.letter()));
        }
        match known.remove(key) {
            Some(id) => tx.write("ir.access", &[id], vals)?,
            None => {
                tx.create("ir.access", vals)?;
            }
        }
    }
    for (_, id) in known {
        if tx.flag("ir.access", id, "declared")? {
            tx.delete("ir.access", &[id])?;
        }
    }
    Ok(())
}
