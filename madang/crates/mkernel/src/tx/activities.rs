//! What somebody has to do about a record, and until when. The right to see it is that of the record, asked again whenever
//! it is read, so nothing is left with those who lose the record.

use super::Tx;
use super::history::of_record;
use crate::def::registry::ModelDef;
use crate::def::rules::Access;
use crate::domain::field;
use crate::system::SYSTEM_USER;
use crate::vals;
use mbase::{Date, DateTime, Error, Res};
use std::collections::BTreeSet;

const MODEL: &str = "mail.activity";
/// In characters.
const MAX_WHAT: usize = 200;

/// What `Tx::add_activity` keeps.
#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    /// Who does it.
    pub user: i64,
    pub what: String,
    pub due: Date,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Close {
    Done,
    /// It isn't to be done any more.
    Dropped,
}

/// One activity as its reader sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Activity {
    pub id: i64,
    pub model: String,
    pub record: i64,
    pub what: String,
    pub due: Option<Date>,
    pub user: String,
    /// Whether the reader is the one who does it.
    pub is_own: bool,
    pub author: String,
    /// Nothing while it is open.
    pub closed: Option<Closed>,
    pub may_finish: bool,
    pub may_drop: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Closed {
    pub how: Close,
    pub at: Option<DateTime>,
    pub user: String,
}

impl Tx<'_> {
    /// Gives somebody something to do about a record. Both the user and that person have to be able to read it.
    pub fn add_activity(&mut self, model: &str, id: i64, task: &Task) -> Res<i64> {
        let known = self.reg.model(model)?;
        if known.closed || model.starts_with("ir.") {
            return Err(Error::Bug(format!(
                "nobody has to do anything about {model}"
            )));
        }
        let what = task.what.trim();
        if what.is_empty() || what.chars().count() > MAX_WHAT || what.chars().any(char::is_control)
        {
            return Err(Error::Invalid(format!(
                "'할 일'은 {MAX_WHAT}자까지의 한 줄로 적으십시오."
            )));
        }
        self.check_present(known, id)?;
        if !self.can_do(known, id, task.user)? {
            return Err(Error::Invalid(
                "'맡을 사람'이 이 문서를 볼 수 없어 맡길 수 없습니다.".to_string(),
            ));
        }
        let vals = vals! {
            "model" => model,
            "res_id" => id,
            "what" => what,
            "due" => task.due,
            "user_id" => task.user,
            "author_id" => self.uid,
        };
        self.op(|tx| {
            let activity = tx.sudo(|tx| tx.create(MODEL, vals))?;
            tx.tell(task.user, model, id, "given", activity)?;
            Ok(activity)
        })
    }

    /// What is to be done about a record that the user may read, the most urgent first, and then the last `closed` that
    /// are over, the latest first.
    pub fn activities(&mut self, model: &str, id: i64, closed: usize) -> Res<Vec<Activity>> {
        let known = self.reg.model(model)?;
        self.check_present(known, id)?;
        let is_open = || field("state").eq("open");
        let ids = self.sudo(|tx| {
            let mut ids = tx.search(MODEL, of_record(known, id).and(is_open()))?;
            let mut over = tx.search(MODEL, of_record(known, id).and(is_open().negate()))?;
            let mut keyed = Vec::new();
            for id in over.drain(..) {
                keyed.push((tx.datetime(MODEL, id, "closed_at")?, id));
            }
            keyed.sort_unstable_by(|one, other| other.cmp(one));
            ids.extend(keyed.into_iter().take(closed).map(|(_, id)| id));
            Ok(ids)
        })?;
        let mut found = Vec::new();
        for id in ids {
            found.push(self.activity(id)?);
        }
        Ok(found)
    }

    /// What the user has to do, the most urgent first. Without what is about records that the user can't read any more.
    pub fn own_activities(&mut self) -> Res<Vec<Activity>> {
        let mine = field("user_id").eq(self.uid).and(field("state").eq("open"));
        let mut found = Vec::new();
        for id in self.sudo(|tx| tx.search(MODEL, mine))? {
            if self.has_subject(id)? {
                found.push(self.activity(id)?);
            }
        }
        Ok(found)
    }

    /// Closes an activity. Whoever does it or gave it may say that it is done, and so may everybody who may change the
    /// record, since the two may be gone. The one who does it can't drop it.
    pub fn close_activity(&mut self, id: i64, how: Close) -> Res<()> {
        let gone = || Error::NotFound("찾는 할 일이 없습니다.".to_string());
        if !self.has_row(self.reg.model(MODEL)?.no, id)? || !self.has_subject(id)? {
            return Err(gone());
        }
        let found = self.activity(id)?;
        if found.closed.is_some() {
            return Err(Error::Invalid("이미 끝난 할 일입니다.".to_string()));
        }
        let (is_allowed, state) = match how {
            Close::Done => (found.may_finish, "done"),
            Close::Dropped => (found.may_drop, "dropped"),
        };
        if !is_allowed {
            return Err(Error::Access(
                "맡은 사람, 맡긴 사람, 문서를 고칠 수 있는 사람만 할 수 있습니다.".to_string(),
            ));
        }
        let vals = vals! {
            "state" => state,
            "closed_at" => self.now,
            "closed_by_id" => self.uid,
        };
        self.op(|tx| {
            tx.sudo(|tx| tx.write(MODEL, &[id], vals))?;
            let mut concerned = BTreeSet::new();
            for name in ["user_id", "author_id"] {
                concerned.extend(tx.sudo(|tx| tx.link(MODEL, id, name))?);
            }
            for user in concerned {
                tx.tell(user, &found.model, found.record, "closed", id)?;
            }
            Ok(())
        })
    }

    /// Whether there still is a record that it is about, and the user may read it. A module may be gone with its models.
    fn has_subject(&mut self, id: i64) -> Res<bool> {
        let (model, record) = self.subject(id)?;
        Ok(self.reg.has_model(&model) && self.may_record(&model, record, Access::Read)?)
    }

    fn subject(&mut self, id: i64) -> Res<(String, i64)> {
        self.sudo(|tx| Ok((tx.text(MODEL, id, "model")?, tx.int(MODEL, id, "res_id")?)))
    }

    fn activity(&mut self, id: i64) -> Res<Activity> {
        let (model, record) = self.subject(id)?;
        let may_change = self.may_record(&model, record, Access::Update)?;
        let reader = self.uid;
        self.sudo(|tx| {
            let state = tx.text(MODEL, id, "state")?;
            let how = match state.as_str() {
                "done" => Some(Close::Done),
                "dropped" => Some(Close::Dropped),
                _ => None,
            };
            let closed = match how {
                Some(how) => Some(Closed {
                    how,
                    at: tx.datetime(MODEL, id, "closed_at")?,
                    user: tx.link_label(MODEL, id, "closed_by_id")?,
                }),
                None => None,
            };
            let is_own = tx.link(MODEL, id, "user_id")? == Some(reader);
            let may_drop = may_change || tx.link(MODEL, id, "author_id")? == Some(reader);
            Ok(Activity {
                id,
                what: tx.text(MODEL, id, "what")?,
                due: tx.date(MODEL, id, "due")?,
                user: tx.link_label(MODEL, id, "user_id")?,
                is_own,
                author: tx.link_label(MODEL, id, "author_id")?,
                may_finish: closed.is_none() && (is_own || may_drop),
                may_drop: closed.is_none() && may_drop,
                closed,
                model,
                record,
            })
        })
    }

    /// Whether this is a person who works here and may read the record. A connection has an account, but does nothing.
    pub(super) fn can_do(&mut self, model: &ModelDef, id: i64, user: i64) -> Res<bool> {
        let is_person = self.sudo(|tx| {
            Ok(user != SYSTEM_USER
                && tx.exists("res.users", user)?
                && tx.links("res.users", user, "connection_ids")?.is_empty())
        })?;
        if !is_person {
            return Ok(false);
        }
        match self.as_user(user, None, |tx| {
            tx.may_record(&model.name, id, Access::Read)
        }) {
            Err(Error::Access(_)) => Ok(false),
            found => found,
        }
    }

    pub(super) fn drop_activities(&mut self, model: &ModelDef, ids: &BTreeSet<i64>) -> Res<()> {
        if model.closed || model.name.starts_with("ir.") {
            return Ok(());
        }
        self.sudo(|tx| {
            for id in ids {
                let found = tx.search(MODEL, of_record(model, *id))?;
                if !found.is_empty() {
                    tx.delete(MODEL, &found)?;
                }
            }
            Ok(())
        })
    }
}
