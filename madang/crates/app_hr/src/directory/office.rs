//! Reads what the plan has to know.

use super::plan::{Account, Employee, Known, ON_ACCOUNT, Office, Right, TEXTS, Texts};
use super::{MODEL, PERSON, RIGHT, seal};
use crate::{department, employee};
use app_base::{SYSTEM, user};
use mbase::Res;
use mkernel::*;
use std::collections::{BTreeMap, BTreeSet};

/// Runs with `sudo`.
pub(super) fn read(tx: &mut Tx, directory: i64) -> Res<Office> {
    let keys = keys(tx)?;
    let employees = employees(tx, &keys)?;
    let number = |value: i64| usize::try_from(value).unwrap_or(0);
    Ok(Office {
        is_first: tx.datetime(MODEL, directory, "last_success")?.is_none(),
        company: tx.link(MODEL, directory, "company_id")?.unwrap_or(0),
        companies: companies(tx)?,
        account_group: tx.text(MODEL, directory, "account_group")?,
        rights: rights(tx, directory)?,
        least: number(tx.int(MODEL, directory, "least")?),
        percent: number(tx.int(MODEL, directory, "percent")?),
        known: known(tx, directory)?,
        accounts: accounts(tx, &employees)?,
        employees,
        departments: departments(tx)?,
        reserved: BTreeSet::from([tx.xid("base.admin")?, tx.xid("base.system_user")?]),
    })
}

fn all(tx: &mut Tx, model: &str) -> Res<Vec<i64>> {
    tx.page(model, &Query::new(Domain::All).order("id").archived())
}

fn companies(tx: &mut Tx) -> Res<BTreeMap<String, i64>> {
    let mut companies = BTreeMap::new();
    for id in tx.search("res.company", Domain::All)? {
        companies.insert(tx.text("res.company", id, "name")?, id);
    }
    Ok(companies)
}

fn rights(tx: &mut Tx, directory: i64) -> Res<Vec<Right>> {
    let mut rights = Vec::new();
    for id in tx.search(RIGHT, field("directory_id").eq(directory))? {
        rights.push(Right {
            key: tx.text(RIGHT, id, "key")?,
            name: tx.text(RIGHT, id, "name")?,
            group: tx.link(RIGHT, id, "group_id")?.unwrap_or(0),
            group_name: tx.text(RIGHT, id, "group_id.name")?,
        });
    }
    Ok(rights)
}

fn known(tx: &mut Tx, directory: i64) -> Res<BTreeMap<String, Known>> {
    let mut known = BTreeMap::new();
    for id in tx.search(PERSON, field("directory_id").eq(directory))? {
        let person = Known {
            employee: tx.link(PERSON, id, "employee_id")?.unwrap_or(0),
            missed: tx.int(PERSON, id, "missed")?,
            seal: seal::read(&tx.text(PERSON, id, "seal")?)?,
        };
        known.insert(tx.text(PERSON, id, "key")?, person);
    }
    Ok(known)
}

/// The key of each employee who is linked, in any directory.
fn keys(tx: &mut Tx) -> Res<BTreeMap<i64, String>> {
    let mut keys = BTreeMap::new();
    for id in tx.search(PERSON, Domain::All)? {
        if let Some(employee) = tx.link(PERSON, id, "employee_id")? {
            keys.insert(employee, tx.text(PERSON, id, "key")?);
        }
    }
    Ok(keys)
}

fn employees(tx: &mut Tx, keys: &BTreeMap<i64, String>) -> Res<BTreeMap<i64, Employee>> {
    let today = tx.today();
    let mut employees = BTreeMap::new();
    for id in all(tx, employee::MODEL)? {
        let mut texts = Texts::new();
        for (name, _) in TEXTS {
            texts.insert(name.to_string(), tx.text(employee::MODEL, id, name)?);
        }
        let place = tx.link(employee::MODEL, id, "department_id")?;
        let (department, is_department_used) = match place {
            Some(place) => (
                tx.text(department::MODEL, place, "name")?,
                tx.flag(department::MODEL, place, "active")?,
            ),
            None => (String::new(), true),
        };
        let hired = tx.date(employee::MODEL, id, "hired_on")?;
        let employee = Employee {
            texts,
            company: tx.link(employee::MODEL, id, "company_id")?.unwrap_or(0),
            department,
            is_department_used,
            boss: tx.link(employee::MODEL, id, "manager_id")?,
            works: tx.text(employee::MODEL, id, "state")? == "working",
            is_early: hired.is_some_and(|hired| hired > today),
            account: tx.link(employee::MODEL, id, "user_id")?,
            key: keys.get(&id).cloned(),
        };
        employees.insert(id, employee);
    }
    Ok(employees)
}

fn accounts(tx: &mut Tx, employees: &BTreeMap<i64, Employee>) -> Res<BTreeMap<i64, Account>> {
    let mut jobs: BTreeMap<i64, Vec<(i64, i64)>> = BTreeMap::new();
    for (id, employee) in employees {
        if let Some(account) = employee.account.filter(|_| employee.works) {
            let job = (*id, employee.company);
            jobs.entry(account).or_default().push(job);
        }
    }
    let admins = admins(tx)?;
    let mut accounts = BTreeMap::new();
    for id in all(tx, user::MODEL)? {
        let mut texts = Texts::new();
        for name in ON_ACCOUNT {
            texts.insert(name.to_string(), tx.text(user::MODEL, id, name)?);
        }
        let groups = tx.links(user::MODEL, id, "group_ids")?;
        let given = tx.links(user::MODEL, id, "directory_group_ids")?;
        let login = tx.text(user::MODEL, id, "login")?;
        let account = Account {
            texts,
            is_active: tx.flag(user::MODEL, id, "active")?,
            has_password: !tx.text(user::MODEL, id, "password")?.is_empty(),
            is_admin: login != user::SYSTEM_LOGIN
                && tx.links(user::MODEL, id, "connection_ids")?.is_empty()
                && groups.iter().any(|group| admins.contains(group)),
            login,
            is_closed_by_sync: tx.flag(user::MODEL, id, "closed_by_sync")?,
            companies: tx.links(user::MODEL, id, "company_ids")?,
            groups: groups.into_iter().collect(),
            given: given.into_iter().collect(),
            jobs: jobs.remove(&id).unwrap_or_default(),
        };
        accounts.insert(id, account);
    }
    Ok(accounts)
}

/// The groups that make somebody an administrator, also through others.
fn admins(tx: &mut Tx) -> Res<BTreeSet<i64>> {
    let mut groups = BTreeSet::new();
    let mut open = vec![tx.xid(&format!("group/{SYSTEM}"))?];
    while let Some(group) = open.pop() {
        if groups.insert(group) {
            open.extend(tx.search("res.groups", field("implied_ids").eq(group))?);
        }
    }
    Ok(groups)
}

fn departments(tx: &mut Tx) -> Res<BTreeMap<(i64, String), bool>> {
    let mut departments = BTreeMap::new();
    for id in all(tx, department::MODEL)? {
        let company = tx.link(department::MODEL, id, "company_id")?.unwrap_or(0);
        let name = tx.text(department::MODEL, id, "name")?;
        let is_used = tx.flag(department::MODEL, id, "active")?;
        departments.insert((company, name), is_used);
    }
    Ok(departments)
}
