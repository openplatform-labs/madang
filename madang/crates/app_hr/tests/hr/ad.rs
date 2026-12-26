//! A made up directory, and the program that reads it.

use crate::setup::Office;
use app_hr::directory::{self, End, Kind};
use mbase::{Json, Res};
use mkernel::*;
use std::collections::{BTreeMap, BTreeSet};

pub const USERS: &str = "g-users";
pub const SALES: &str = "g-sales";

#[derive(Debug, Clone, Default)]
pub struct Man {
    pub login: String,
    pub is_active: bool,
    pub fields: BTreeMap<&'static str, String>,
}

impl Man {
    pub fn with(mut self, name: &'static str, value: &str) -> Man {
        self.fields.insert(name, value.to_string());
        self
    }
}

/// Active, and with a name.
pub fn man(login: &str, name: &str) -> Man {
    let man = Man {
        login: login.to_string(),
        is_active: true,
        ..Man::default()
    };
    man.with("name", name)
}

#[derive(Debug, Clone, Default)]
pub struct Ad {
    pub people: BTreeMap<String, Man>,
    pub groups: BTreeMap<String, BTreeSet<String>>,
}

impl Ad {
    pub fn new() -> Ad {
        let mut ad = Ad::default();
        ad.groups.insert(USERS.to_string(), BTreeSet::new());
        ad
    }

    /// The id is `id-` and the login.
    pub fn add(&mut self, man: Man) -> String {
        let key = format!("id-{}", man.login);
        self.people.insert(key.clone(), man);
        key
    }

    /// With an account.
    pub fn add_user(&mut self, man: Man) -> String {
        let key = self.add(man);
        self.join(USERS, &key);
        key
    }

    pub fn join(&mut self, group: &str, key: &str) {
        let members = self.groups.entry(group.to_string()).or_default();
        members.insert(key.to_string());
    }

    pub fn quit(&mut self, group: &str, key: &str) {
        if let Some(members) = self.groups.get_mut(group) {
            members.remove(key);
        }
    }

    pub fn man(&mut self, key: &str) -> &mut Man {
        self.people.get_mut(key).unwrap()
    }

    pub fn people_rows(&self) -> Vec<Json> {
        let rows = self.people.iter().map(|(key, man)| {
            let mut row = vec![
                ("id", Json::from(key.as_str())),
                ("login", Json::from(man.login.as_str())),
                ("active", Json::Bool(man.is_active)),
            ];
            for (name, value) in &man.fields {
                row.push((*name, Json::from(value.as_str())));
            }
            Json::obj(row)
        });
        rows.collect()
    }

    pub fn group_rows(&self) -> Vec<Json> {
        let rows = self.groups.iter().map(|(key, members)| {
            let members = members.iter().map(|key| Json::from(key.as_str()));
            Json::obj(vec![
                ("id", Json::from(key.as_str())),
                ("members", Json::Arr(members.collect())),
            ])
        });
        rows.collect()
    }

    /// Sends all of it but doesn't finish.
    pub fn post(&self, tx: &mut Tx, directory: i64) -> Res<i64> {
        let run = directory::begin(tx, directory)?;
        for (number, rows) in (0..).zip(self.people_rows().chunks(500)) {
            let rows = Json::Arr(rows.to_vec());
            directory::take(tx, run, Kind::People, number, &rows)?;
        }
        let rows = Json::Arr(self.group_rows());
        directory::take(tx, run, Kind::Groups, 0, &rows)?;
        Ok(run)
    }

    pub fn finish(&self, tx: &mut Tx, run: i64) -> Res<End> {
        directory::finish(tx, run, self.people.len(), self.groups.len())
    }

    pub fn send(&self, office: &Office, directory: i64) -> Res<End> {
        let run = office.system(|tx| self.post(tx, directory))?;
        office.system(|tx| self.finish(tx, run))
    }

    /// Sends it, and lets the administrator approve if that is asked for.
    pub fn settle(&self, office: &Office, directory: i64) -> Res<()> {
        if self.send(office, directory)? == End::Waiting {
            approve(office, office.admin)?;
        }
        Ok(())
    }
}

pub fn connect(office: &Office) -> Res<i64> {
    office.as_user(office.admin, |tx| {
        let vals = vals! { "name" => "본사 AD", "account_group" => USERS };
        tx.create(directory::MODEL, vals)
    })
}

/// Who is in `SALES` gets the group `hr.user`.
pub fn map_sales(office: &Office, directory: i64) -> Res<i64> {
    office.as_user(office.admin, |tx| {
        let group = tx.find("res.groups", field("code").eq("hr.user"))?;
        let vals = vals! {
            "directory_id" => directory, "name" => "Sales", "key" => SALES, "group_id" => group,
        };
        tx.create(directory::RIGHT, vals)
    })
}

pub fn waiting(office: &Office) -> Res<Option<i64>> {
    office.system(|tx| tx.find(directory::RUN, field("state").eq("waiting")))
}

pub fn on_run(office: &Office, user: i64, action: &str) -> Res<Outcome> {
    let run = waiting(office)?.expect("nothing waits");
    office.as_user(user, |tx| {
        tx.run_action(directory::RUN, action, &[run], &vals! {})
    })
}

pub fn approve(office: &Office, user: i64) -> Res<Outcome> {
    on_run(office, user, "approve")
}

pub fn link(office: &Office, name: &str) -> Res<Outcome> {
    office.as_user(office.admin, |tx| {
        let held = field("name").eq(name).and(field("is_open").eq(true));
        let item = tx
            .find(directory::ITEM, held)?
            .expect("nobody of this name is held");
        tx.run_action(directory::ITEM, "link", &[item], &vals! {})
    })
}

/// What is said about somebody in the latest list, `changes` and `reason`.
pub fn told(office: &Office, name: &str) -> Res<(String, String)> {
    office.system(|tx| {
        let query = Query::new(field("name").eq(name))
            .order("id desc")
            .page(0, 1);
        let items = tx.page(directory::ITEM, &query)?;
        let item = *items.first().expect("nothing is said about this one");
        Ok((
            tx.text(directory::ITEM, item, "changes")?,
            tx.text(directory::ITEM, item, "reason")?,
        ))
    })
}
