//! Does what a plan says, all of it in one transaction.

use super::plan::{AccountStep, Boss, Step};
use super::{PERSON, seal};
use crate::employee::{companies_of, keep_companies};
use crate::{department, employee};
use app_base::user;
use mbase::{Error, Res};
use mkernel::*;
use std::collections::BTreeMap;

/// The employees of all who are linked or new, by their key.
type People = BTreeMap<String, i64>;

/// Runs with `sudo`. `source` is what the history of an account names.
pub(super) fn carry_out(tx: &mut Tx, directory: i64, source: &str, steps: &[Step]) -> Res<()> {
    tx.together(|tx| {
        let mut links = links(tx, directory)?;
        let mut people = People::new();
        for step in steps {
            let id = match step.employee {
                Some(id) => {
                    change(tx, step, id)?;
                    id
                }
                None if step.act == super::plan::Act::Hold => continue,
                None => create(tx, step)?,
            };
            people.insert(step.key.clone(), id);
            access(tx, source, step, id)?;
        }
        for step in steps {
            let Some(id) = people.get(&step.key).copied() else {
                continue;
            };
            let boss = boss(tx, step, id, &people)?;
            let link = links.remove(&step.key);
            note(tx, directory, step, id, link, boss)?;
        }
        Ok(())
    })
}

fn links(tx: &mut Tx, directory: i64) -> Res<BTreeMap<String, i64>> {
    let mut links = BTreeMap::new();
    for id in tx.search(PERSON, field("directory_id").eq(directory))? {
        links.insert(tx.text(PERSON, id, "key")?, id);
    }
    Ok(links)
}

fn change(tx: &mut Tx, step: &Step, id: i64) -> Res<()> {
    let mut vals = values(tx, step)?;
    match step.works {
        Some(true) => {
            vals.put("state", "working");
            vals.put("left_on", Value::Null);
        }
        Some(false) => {
            vals.put("state", "left");
            vals.put("left_on", tx.today());
        }
        None => {}
    }
    if vals.is_empty() {
        return Ok(());
    }
    tx.write(employee::MODEL, &[id], vals)
}

fn create(tx: &mut Tx, step: &Step) -> Res<i64> {
    let vals = values(tx, step)?.set("company_id", step.company);
    tx.create(employee::MODEL, vals)
}

fn values(tx: &mut Tx, step: &Step) -> Res<Vals> {
    let mut vals = Vals::new();
    for (name, value) in &step.texts {
        vals.put(name, value);
    }
    if let Some(name) = &step.department {
        vals.put("department_id", place(tx, step.company, name)?);
    }
    Ok(vals)
}

/// A department of this name, which is made if there is none. What stands above it is decided here, not in the directory.
fn place(tx: &mut Tx, company: i64, name: &str) -> Res<Option<i64>> {
    if name.is_empty() {
        return Ok(None);
    }
    let known = field("company_id").eq(company).and(field("name").eq(name));
    if let Some(id) = tx.find(department::MODEL, known)? {
        return Ok(Some(id));
    }
    let vals = vals! { "name" => name, "company_id" => company };
    Ok(Some(tx.create(department::MODEL, vals)?))
}

fn access(tx: &mut Tx, source: &str, step: &Step, employee: i64) -> Res<()> {
    let account = match (step.access, step.account) {
        (AccountStep::Create, _) => create_account(tx, step, employee)?,
        (_, Some(account)) => account,
        (_, None) => return Ok(()),
    };
    let mut vals = Vals::new();
    for (name, value) in &step.account_texts {
        vals.put(name, value);
    }
    let mut groups: Vec<Cmd> = step.give.iter().map(|id| Cmd::Link(*id)).collect();
    groups.extend(step.take.iter().map(|id| Cmd::Unlink(*id)));
    if !groups.is_empty() {
        vals.put("group_ids", groups.clone());
        vals.put("directory_group_ids", groups);
    }
    match step.access {
        AccountStep::Close { leaves } => {
            vals.put("active", false);
            vals.put("closed_by_sync", true);
            if leaves {
                vals.put("password", "");
            }
        }
        AccountStep::Wipe => vals.put("password", ""),
        AccountStep::Open => {
            vals.put("active", true);
            vals.put("closed_by_sync", false);
        }
        _ => {}
    }
    if !vals.is_empty() {
        tx.write(user::MODEL, &[account], vals)?;
    }
    match step.access {
        AccountStep::Open => {
            let jobs = companies_of(tx, account)?;
            keep_companies(tx, account, jobs, step.company)?;
        }
        AccountStep::Widen => {
            let more = vec![Cmd::Link(step.company)];
            tx.set(user::MODEL, account, "company_ids", more)?;
        }
        AccountStep::Narrow { next } => {
            let mut rest = tx.links(user::MODEL, account, "company_ids")?;
            rest.retain(|company| *company != step.company);
            keep_companies(tx, account, rest, next)?;
        }
        _ => {}
    }
    let is_told = step.access != AccountStep::Keep
        || !step.account_texts.is_empty()
        || !step.give.is_empty()
        || !step.take.is_empty();
    if is_told {
        let words = step.account_words.join("\n");
        tx.post(user::MODEL, account, &format!("{source}\n{words}"))?;
    }
    Ok(())
}

/// Without a password, so nobody can log in before an administrator has set one.
fn create_account(tx: &mut Tx, step: &Step, employee: i64) -> Res<i64> {
    let vals = vals! {
        "name" => tx.text(employee::MODEL, employee, "name")?,
        "login" => step.login.as_str(),
        "email" => tx.text(employee::MODEL, employee, "email")?,
        "phone" => tx.text(employee::MODEL, employee, "phone")?,
        "company_id" => step.company,
        "company_ids" => vec![step.company],
    };
    let account = tx.create(user::MODEL, vals)?;
    tx.set(employee::MODEL, employee, "user_id", account)?;
    Ok(account)
}

/// Gives the number of the boss if it had to be found first.
fn boss(tx: &mut Tx, step: &Step, id: i64, people: &People) -> Res<Option<i64>> {
    let (boss, found) = match &step.boss {
        None => return Ok(None),
        Some(Boss::Nobody) => (None, None),
        Some(Boss::Employee(boss)) => (Some(*boss), None),
        Some(Boss::New(key)) => {
            let boss = people.get(key).copied();
            let boss = boss.ok_or_else(|| Error::Bug(format!("the plan has no boss {key}")))?;
            (Some(boss), Some(boss))
        }
    };
    tx.set(employee::MODEL, id, "manager_id", boss)?;
    Ok(found)
}

/// Writes down what came from the directory.
fn note(
    tx: &mut Tx,
    directory: i64,
    step: &Step,
    id: i64,
    link: Option<i64>,
    boss: Option<i64>,
) -> Res<()> {
    let mut vals = Vals::new();
    if step.is_sealed_anew {
        let mut values = step.seal.clone();
        if let Some(boss) = boss {
            values.insert("boss".to_string(), boss.to_string());
        }
        vals.put("seal", seal::write(&values));
    }
    if let Some(missed) = step.missed {
        vals.put("missed", missed);
    }
    match link {
        Some(_) if vals.is_empty() => Ok(()),
        Some(link) => tx.write(PERSON, &[link], vals),
        None => {
            let vals = vals
                .set("directory_id", directory)
                .set("key", &step.key)
                .set("employee_id", id);
            tx.create(PERSON, vals)?;
            Ok(())
        }
    }
}
