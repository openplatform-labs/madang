//! Who follows a record, and what has happened to it that they haven't looked at yet. To follow gives no right. News only
//! name what they are about, and its words are read with the rights that the reader has at that moment: whoever loses the
//! record, its history or a field loses the news about it too.

use super::history::of_record;
use super::{Close, LogChange, Tx};
use crate::def::registry::ModelDef;
use crate::def::rules::Access;
use crate::domain::field;
use crate::vals;
use mbase::{DateTime, Error, Res};
use std::collections::BTreeSet;

const FOLLOWER: &str = "mail.follower";
const NEWS: &str = "mail.news";
/// For one user. The oldest go first: the records themselves have it all.
const MAX_NEWS: usize = 200;

/// Something that somebody else has done.
#[derive(Debug, Clone, PartialEq)]
pub struct News {
    pub id: i64,
    pub model: String,
    pub record: i64,
    pub at: Option<DateTime>,
    pub author: String,
    pub what: Told,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Told {
    Note(String),
    Changed(Vec<LogChange>),
    /// A rule with this name wants the user to know of the change.
    Rule(String),
    /// What was said with somebody outside.
    Letter {
        other: String,
        subject: String,
        /// It isn't certain who has sent it, and the user may decide about it.
        is_held: bool,
    },
    /// The user has to do this.
    Given(String),
    /// An activity that the user has given or had to do.
    Closed(String, Close),
    /// The draft that the user has asked for has come, or won't.
    Draft(bool),
}

impl Tx<'_> {
    /// Begins or ends to follow a record that the user may read.
    pub fn follow_record(&mut self, model: &str, id: i64, is_on: bool) -> Res<()> {
        let known = self.reg.model(model)?;
        if known.closed || model.starts_with("ir.") {
            return Err(Error::Bug(format!("nobody follows {model}")));
        }
        self.check_present(known, id)?;
        let user = self.uid;
        let mine = of_record(known, id).and(field("user_id").eq(user));
        let found = self.sudo(|tx| tx.search(FOLLOWER, mine))?;
        if !is_on {
            return self.op(|tx| tx.sudo(|tx| tx.delete(FOLLOWER, &found)));
        }
        if !found.is_empty() {
            return Ok(());
        }
        if !self.can_do(known, id, user)? {
            return Err(Error::Access("사람만 문서를 따를 수 있습니다.".to_string()));
        }
        let vals = vals! { "model" => model, "res_id" => id, "user_id" => user };
        self.op(|tx| tx.sudo(|tx| tx.create(FOLLOWER, vals)))?;
        Ok(())
    }

    /// The users who follow a record that the user may read, by name. Those who can't read it any more are left out, since
    /// they hear nothing.
    pub fn followers(&mut self, model: &str, id: i64) -> Res<Vec<(i64, String)>> {
        let known = self.reg.model(model)?;
        self.check_present(known, id)?;
        let mut found = Vec::new();
        for user in self.following(known, id)? {
            if self.can_do(known, id, user)? {
                found.push((user, self.sudo(|tx| tx.label("res.users", user))?));
            }
        }
        found.sort_by(|one, other| one.1.cmp(&other.1).then(one.0.cmp(&other.0)));
        Ok(found)
    }

    /// What the user hasn't looked at yet, the latest first.
    pub fn own_news(&mut self) -> Res<Vec<News>> {
        let mine = field("user_id").eq(self.uid);
        let mut found = Vec::new();
        for id in self.sudo(|tx| tx.search(NEWS, mine))? {
            found.extend(self.news(id)?);
        }
        Ok(found)
    }

    /// The user has looked at the record, so what is new about it isn't any more.
    pub fn see_record(&mut self, model: &str, id: i64) -> Res<()> {
        let known = self.reg.model(model)?;
        self.end_notices(known, id)?;
        let seen = of_record(known, id).and(field("user_id").eq(self.uid));
        let found = self.sudo(|tx| tx.search(NEWS, seen))?;
        if found.is_empty() {
            return Ok(());
        }
        self.op(|tx| tx.sudo(|tx| tx.delete(NEWS, &found)))
    }

    /// As `see_record`, for the record that one of the user's news is about.
    pub fn see_news(&mut self, id: i64) -> Res<()> {
        let gone = || Error::NotFound("찾는 알림이 없습니다.".to_string());
        if !self.has_row(self.reg.model(NEWS)?.no, id)? {
            return Err(gone());
        }
        let user = self.uid;
        if self.sudo(|tx| tx.link(NEWS, id, "user_id"))? != Some(user) {
            return Err(gone());
        }
        let found = self.news(id)?.ok_or_else(gone)?;
        self.see_record(&found.model, found.record)
    }

    /// One of the user's news, or nothing if they may not read what it is about, or if it is gone.
    pub(super) fn news(&mut self, id: i64) -> Res<Option<News>> {
        let (model, record, kind, source) = self.sudo(|tx| {
            Ok((
                tx.text(NEWS, id, "model")?,
                tx.int(NEWS, id, "res_id")?,
                tx.text(NEWS, id, "kind")?,
                tx.int(NEWS, id, "source")?,
            ))
        })?;
        if !self.reg.has_model(&model) || !self.may_record(&model, record, Access::Read)? {
            return Ok(None);
        }
        let known = self.reg.model(&model)?;
        let what = match kind.as_str() {
            "log" => self.told_log(known, source)?,
            "letter" => self.told_letter(known, source)?,
            "draft" => self.is_written(source)?.map(Told::Draft),
            _ => self.told_activity(source, &kind)?,
        };
        let Some(what) = what else {
            return Ok(None);
        };
        self.sudo(|tx| {
            Ok(Some(News {
                id,
                at: tx.datetime(NEWS, id, "date")?,
                author: tx.link_label(NEWS, id, "author_id")?,
                model,
                record,
                what,
            }))
        })
    }

    fn told_log(&mut self, model: &ModelDef, entry: i64) -> Res<Option<Told>> {
        if !model.logged || !self.is_told_history(model)? || !self.is_kept("mail.log", entry)? {
            return Ok(None);
        }
        let kind = self.sudo(|tx| tx.text("mail.log", entry, "kind"))?;
        if kind == "note" || kind == "rule" {
            let body = self.sudo(|tx| tx.text("mail.log", entry, "body"))?;
            let name = || body.lines().next().unwrap_or_default().to_string();
            return Ok(Some(match kind.as_str() {
                "rule" => Told::Rule(name()),
                _ => Told::Note(body),
            }));
        }
        let changes = self.visible_changes(model, entry)?;
        Ok((!changes.is_empty()).then_some(Told::Changed(changes)))
    }

    fn told_letter(&mut self, model: &ModelDef, message: i64) -> Res<Option<Told>> {
        let name = "mail.message";
        let may_read = match &model.talks {
            Some(talks) => self.is_reader(talks)?,
            None => false,
        };
        if !may_read || !self.is_kept(name, message)? {
            return Ok(None);
        }
        let company = self.sudo(|tx| tx.link(name, message, "company_id"))?;
        if !self.sudo && !company.is_some_and(|it| self.companies.contains(&it)) {
            return Ok(None);
        }
        let is_held = self.held(message)?.is_some_and(|it| it.kept_by.is_empty());
        if let Some(talks) = &model.talks
            && is_held
            && !self.is_in_one(&talks.senders)?
        {
            return Ok(None);
        }
        self.sudo(|tx| {
            let end = match tx.text(name, message, "way")?.as_str() {
                "in" => "sender",
                _ => "receiver",
            };
            Ok(Some(Told::Letter {
                other: tx.text(name, message, end)?,
                subject: tx.text(name, message, "subject")?,
                is_held,
            }))
        })
    }

    fn told_activity(&mut self, activity: i64, kind: &str) -> Res<Option<Told>> {
        let name = "mail.activity";
        if !self.is_kept(name, activity)? {
            return Ok(None);
        }
        let (what, state) = self.sudo(|tx| {
            Ok((
                tx.text(name, activity, "what")?,
                tx.text(name, activity, "state")?,
            ))
        })?;
        Ok(match (kind, state.as_str()) {
            ("given", "open") => Some(Told::Given(what)),
            ("closed", "done") => Some(Told::Closed(what, Close::Done)),
            ("closed", "dropped") => Some(Told::Closed(what, Close::Dropped)),
            _ => None,
        })
    }

    fn is_kept(&mut self, model: &str, id: i64) -> Res<bool> {
        self.has_row(self.reg.model(model)?.no, id)
    }

    fn following(&mut self, model: &ModelDef, id: i64) -> Res<Vec<i64>> {
        self.sudo(|tx| {
            let mut users = Vec::new();
            for follower in tx.search(FOLLOWER, of_record(model, id))? {
                users.extend(tx.link(FOLLOWER, follower, "user_id")?);
            }
            Ok(users)
        })
    }

    pub(super) fn is_following(&mut self, model: &str, id: i64, user: i64) -> Res<bool> {
        let known = self.reg.model(model)?;
        Ok(self.following(known, id)?.contains(&user))
    }

    /// Tells those who follow the record. `source` is an entry of its history or a message.
    pub(super) fn tell_followers(
        &mut self,
        model: &str,
        id: i64,
        kind: &str,
        source: i64,
    ) -> Res<()> {
        let known = self.reg.model(model)?;
        for user in self.following(known, id)? {
            self.tell(user, model, id, kind, source)?;
        }
        Ok(())
    }

    /// Nobody hears of what they have done themselves.
    pub(super) fn tell(
        &mut self,
        user: i64,
        model: &str,
        id: i64,
        kind: &str,
        source: i64,
    ) -> Res<()> {
        let author = self.uid;
        if user == author {
            return Ok(());
        }
        let vals = vals! {
            "user_id" => user,
            "model" => model,
            "res_id" => id,
            "kind" => kind,
            "source" => source,
            "author_id" => author,
            "date" => self.now,
        };
        self.sudo(|tx| {
            if !tx.flag("res.users", user, "active")? {
                return Ok(());
            }
            tx.create(NEWS, vals)?;
            tx.queue_notice(user, model, id)?;
            let old = tx.search(NEWS, field("user_id").eq(user))?;
            match old.get(MAX_NEWS..) {
                Some(old) if !old.is_empty() => tx.delete(NEWS, old),
                _ => Ok(()),
            }
        })
    }

    pub(super) fn drop_followers(&mut self, model: &ModelDef, ids: &BTreeSet<i64>) -> Res<()> {
        if model.closed || model.name.starts_with("ir.") {
            return Ok(());
        }
        self.sudo(|tx| {
            for id in ids {
                for name in [FOLLOWER, NEWS] {
                    let found = tx.search(name, of_record(model, *id))?;
                    if !found.is_empty() {
                        tx.delete(name, &found)?;
                    }
                }
            }
            Ok(())
        })
    }
}
