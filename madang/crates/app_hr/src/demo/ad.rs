//! A made up directory whose first synchronization waits for the administrator, since no program reads a real one yet.

use super::{PEOPLE, Person};
use crate::directory::{self, Kind};
use mbase::{Json, Res};
use mkernel::*;

const USERS: &str = "demo-users";
const SALES: &str = "demo-sales";

/// Name, login, department, title. Nobody here knows them yet.
const NEW: &[[&str; 4]] = &[
    ["서신입", "seo", "영업1팀", "영업 담당"],
    ["문신입", "moon", "품질팀", "품질 담당"],
];

/// Comes once, after the people.
pub(super) fn load(tx: &mut Tx) -> Res<()> {
    tx.seed_once("hr.demo.ad", fill)
}

fn fill(tx: &mut Tx) -> Res<()> {
    let vals = vals! { "name" => "모의 AD", "account_group" => USERS };
    let id = tx.create(directory::MODEL, vals)?;
    // Without the module for sales there is nothing to give.
    let sales = tx.find("res.groups", field("code").eq("sales.own"))?;
    if let Some(group) = sales {
        let vals = vals! {
            "directory_id" => id, "name" => "Sales", "key" => SALES, "group_id" => group,
        };
        tx.create(directory::RIGHT, vals)?;
    }
    let mut people: Vec<Json> = PEOPLE.iter().filter(|one| works(one)).map(known).collect();
    people.extend(NEW.iter().map(new));
    let logins = PEOPLE
        .iter()
        .filter(|one| works(one) && !one.login.is_empty());
    let mut users: Vec<Json> = logins.map(|one| key(one.code)).collect();
    users.extend(NEW.iter().map(|[_, login, ..]| key(login)));
    let groups = vec![
        group(USERS, users),
        group(SALES, vec![key("M006"), key("M007"), key("seo")]),
    ];
    let run = directory::begin(tx, id)?;
    let (people_count, group_count) = (people.len(), groups.len());
    directory::take(tx, run, Kind::People, 0, &Json::Arr(people))?;
    directory::take(tx, run, Kind::Groups, 0, &Json::Arr(groups))?;
    directory::finish(tx, run, people_count, group_count)?;
    Ok(())
}

fn works(person: &Person) -> bool {
    person.name != super::LEFT
}

fn key(name: &str) -> Json {
    Json::from(format!("ad-{name}"))
}

fn known(person: &Person) -> Json {
    let login = if person.login.is_empty() {
        person.code.to_lowercase()
    } else {
        person.login.to_string()
    };
    row(
        key(person.code),
        &login,
        &[
            ("name", person.name),
            ("code", person.code),
            ("department", person.department),
            ("title", person.title),
        ],
    )
}

fn new(person: &[&str; 4]) -> Json {
    let [name, login, department, title] = *person;
    let values = [("name", name), ("department", department), ("title", title)];
    row(key(login), login, &values)
}

fn row(key: Json, login: &str, values: &[(&'static str, &str)]) -> Json {
    let mut row = vec![
        ("id", key),
        ("login", Json::from(login)),
        ("active", Json::Bool(true)),
    ];
    row.extend(
        values
            .iter()
            .map(|(name, value)| (*name, Json::from(*value))),
    );
    Json::obj(row)
}

fn group(key: &str, members: Vec<Json>) -> Json {
    Json::obj(vec![
        ("id", Json::from(key)),
        ("members", Json::Arr(members)),
    ])
}
