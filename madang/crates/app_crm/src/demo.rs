//! Eight weeks of selling in the invented company of `app_base::demo`. Everything in it is made up.

mod build;
mod chances;
mod inquiries;

use app_base::user;
use mbase::{Error, Res};
use mkernel::*;

/// Login, name, groups. `sales` is there already.
const PEOPLE: &[(&str, &str, &str)] = &[
    ("sales2", "윤상담", crate::OWN),
    ("manager", "정팀장", crate::MANAGER),
];

/// Fills a new installation once, with the demo of `app_base` below it.
pub fn load(tx: &mut Tx) -> Res<()> {
    app_base::demo::load(tx)?;
    tx.seed_once("crm.demo", fill)
}

/// A chance by its title.
pub fn chance(tx: &mut Tx, name: &str) -> Res<i64> {
    let found = tx.find(crate::lead::MODEL, field("name").eq(name))?;
    found.ok_or_else(|| Error::Bug(format!("the demo has no chance {name}")))
}

fn fill(tx: &mut Tx) -> Res<()> {
    people(tx)?;
    for chance in chances::ALL {
        build::chance(tx, chance)?;
    }
    for inquiry in inquiries::ALL {
        build::inquiry(tx, inquiry)?;
    }
    Ok(())
}

fn people(tx: &mut Tx) -> Res<()> {
    let first = app_base::demo::user(tx, "sales")?;
    user::add_groups(tx, first, &[crate::OWN])?;
    let mut members = vec![first];
    for (login, name, group) in PEOPLE {
        let vals = vals! {
            "name" => *name,
            "login" => *login,
            "email" => format!("{login}@mosang.example"),
        };
        let person = tx.create(user::MODEL, vals)?;
        user::add_groups(tx, person, &[*group])?;
        members.push(person);
    }
    let owner = app_base::demo::user(tx, "director")?;
    user::add_groups(tx, owner, &[crate::ALL])?;
    let leader = app_base::demo::user(tx, "manager")?;
    if let Some(team) = tx.find(crate::team::MODEL, Domain::All)? {
        let vals = vals! { "user_id" => leader, "member_ids" => members };
        tx.write(crate::team::MODEL, &[team], vals)?;
    }
    Ok(())
}
