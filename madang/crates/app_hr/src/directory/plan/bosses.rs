//! Bosses come last, since one may be as new as the people below.

use super::{Act, Boss, Office, Received, Step, change};
use std::collections::BTreeMap;

pub(super) fn find(office: &Office, received: &Received, steps: &mut BTreeMap<String, Step>) {
    let mut found: Vec<(String, Boss)> = Vec::new();
    for (key, person) in &received.people {
        let (Some(boss), Some(step)) = (&person.boss, steps.get(key)) else {
            continue;
        };
        if step.act == Act::Hold || !person.is_active {
            continue;
        }
        if boss.is_empty() {
            found.push((key.clone(), Boss::Nobody));
        } else if boss != key
            && let Some(boss) = resolve(office, steps, boss, step.company)
        {
            found.push((key.clone(), boss));
        }
        // One who left, or stands outside of what was sent, stays as it is here, and may be changed here.
    }
    for (key, boss) in found {
        if let Some(step) = steps.get_mut(&key) {
            write(office, step, boss);
        }
    }
}

fn resolve(
    office: &Office,
    steps: &BTreeMap<String, Step>,
    key: &str,
    company: i64,
) -> Option<Boss> {
    let step = steps.get(key)?;
    if step.act == Act::Hold || step.company != company {
        return None;
    }
    let Some(id) = step.employee else {
        return Some(Boss::New(key.to_string()));
    };
    let works = office.employees.get(&id).is_some_and(|boss| boss.works);
    step.works.unwrap_or(works).then_some(Boss::Employee(id))
}

fn write(office: &Office, step: &mut Step, boss: Boss) {
    let name = |id: i64| {
        let boss = office.employees.get(&id);
        let name = boss.and_then(|boss| boss.texts.get("name"));
        name.cloned().unwrap_or_default()
    };
    let employee = step.employee.and_then(|id| office.employees.get(&id));
    let now = employee.and_then(|employee| employee.boss);
    let (wanted, sealed, words) = match &boss {
        Boss::Nobody => (None, String::new(), String::new()),
        Boss::Employee(id) => (Some(*id), id.to_string(), name(*id)),
        // Replaced by the number of the employee once there is one.
        Boss::New(key) => (None, key.clone(), "새 사원".to_string()),
    };
    step.seal.insert("boss".to_string(), sealed);
    if now != wanted || matches!(boss, Boss::New(_)) {
        let old = now.map(name).unwrap_or_default();
        step.words.push(change("상사", &old, &words));
        step.boss = Some(boss);
    }
}
