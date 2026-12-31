//! News for whoever isn't here: a line in the chat of a person that something has happened to a record. It says only which
//! record. Whether the person may still hear of it is asked at the moment that a connector takes it away.

use super::Tx;
use super::history::of_record;
use super::outbox::{MARK_BYTES, MODEL};
use crate::def::field::DefaultSpec;
use crate::def::registry::ModelDef;
use crate::domain::{Domain, field};
use crate::vals;
use mbase::crypto::{random_bytes, to_hex};
use mbase::{Error, Res};
use std::collections::BTreeSet;

/// Among the models of which a connection may carry something away.
pub(crate) const NOTICES: &str = "mail.news";
const NEWS: &str = "mail.news";
/// For one user. The oldest go first, and nobody misses them.
const MAX_NOTICES: usize = 200;

/// Who is told, and of what. Nothing here says what has happened.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Notice {
    pub model: String,
    pub id: i64,
    pub to: String,
    pub about: String,
}

/// Those in the outbox that aren't letters.
pub(super) fn notices() -> Domain {
    field("message_id").is_empty()
}

impl Tx<'_> {
    /// Puts one in the queue, unless there is one already that the user hasn't followed to the record. One is enough,
    /// however much happens until then.
    pub(super) fn queue_notice(&mut self, user: i64, model: &str, id: i64) -> Res<()> {
        let known = self.reg.model(model)?;
        self.sudo(|tx| {
            if tx.text("res.users", user, "chat_id")?.is_empty() {
                return Ok(());
            }
            let company = match tx.own_company(known, id)? {
                Some(company) => Some(company),
                None => tx.link("res.users", user, "company_id")?,
            };
            let Some(company) = company else {
                return Ok(());
            };
            let open = notices_of(known, id, user).and(field("is_over").eq(false));
            if !tx.has_carrier(company, NOTICES)? || tx.find(MODEL, open)?.is_some() {
                return Ok(());
            }
            let vals = vals! {
                "model" => model,
                "res_id" => id,
                "user_id" => user,
                "company_id" => company,
                "state" => "waiting",
                "mark" => to_hex(&random_bytes(MARK_BYTES)?),
                "not_before" => tx.now,
            };
            tx.create(MODEL, vals)?;
            let mut all = tx.search(MODEL, notices().and(field("user_id").eq(user)))?;
            all.sort_unstable_by(|one, other| other.cmp(one));
            match all.get(MAX_NOTICES..) {
                Some(old) if !old.is_empty() => tx.delete(MODEL, old),
                _ => Ok(()),
            }
        })
    }

    /// The user has been at the record, so the next thing that happens there is worth a new one.
    pub(super) fn end_notices(&mut self, model: &ModelDef, id: i64) -> Res<()> {
        let open = notices_of(model, id, self.uid).and(field("is_over").eq(false));
        let open = self.sudo(|tx| tx.search(MODEL, open))?;
        if open.is_empty() {
            return Ok(());
        }
        self.op(|tx| tx.sudo(|tx| tx.write(MODEL, &open, vals! { "is_over" => true })))
    }

    /// What to tell and where, or nothing if the user has seen it meanwhile or may not hear of it any more.
    pub(super) fn notice_of(&mut self, no: i64) -> Res<Option<Notice>> {
        let (model, id, user) = self.sudo(|tx| {
            Ok((
                tx.text(MODEL, no, "model")?,
                tx.int(MODEL, no, "res_id")?,
                tx.link(MODEL, no, "user_id")?,
            ))
        })?;
        let Some(user) = user.filter(|_| self.reg.has_model(&model)) else {
            return Ok(None);
        };
        // Whatever has happened since the user was there has one of its own.
        let is_over = self.sudo(|tx| tx.flag(MODEL, no, "is_over"))?;
        let to = self.sudo(|tx| tx.text("res.users", user, "chat_id"))?;
        if is_over || to.is_empty() {
            return Ok(None);
        }
        let known = self.reg.model(&model)?;
        let company = self.sudo(|tx| tx.link(MODEL, no, "company_id"))?;
        // As in "오늘": in all companies that the user works in, whichever this one is.
        let about = self.as_user(user, None, |tx| {
            let is_here = match tx.own_company(known, id)? {
                Some(own) => Some(own) == company,
                None => true,
            };
            if is_here && tx.has_news_of(known, id)? {
                Ok(Some(tx.numbered_label(known, id)?))
            } else {
                Ok(None)
            }
        });
        match about {
            Ok(about) => Ok(about.map(|about| Notice {
                model,
                id,
                to,
                about,
            })),
            Err(Error::Access(_) | Error::NotFound(_)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn has_news_of(&mut self, model: &ModelDef, id: i64) -> Res<bool> {
        let own = of_record(model, id).and(field("user_id").eq(self.uid));
        for news in self.sudo(|tx| tx.search(NEWS, own))? {
            if self.news(news)?.is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// What a record is, and its number. Not its name: that may be somebody's, or a subject.
    fn numbered_label(&mut self, model: &ModelDef, id: i64) -> Res<String> {
        for field in &model.fields {
            let def = self.reg.def(*field)?;
            if !matches!(def.default, Some(DefaultSpec::Number(_)))
                || self.check_field(def).is_err()
            {
                continue;
            }
            let number = self.text(&model.name, id, &def.name)?;
            if !number.is_empty() {
                return Ok(format!("{} {number}", model.label));
            }
        }
        Ok(format!("{} #{id}", model.label))
    }

    pub(super) fn drop_notices(&mut self, model: &ModelDef, ids: &BTreeSet<i64>) -> Res<()> {
        self.sudo(|tx| {
            for id in ids {
                let found = tx.search(MODEL, notices().and(of_record(model, *id)))?;
                if !found.is_empty() {
                    tx.delete(MODEL, &found)?;
                }
            }
            Ok(())
        })
    }
}

fn notices_of(model: &ModelDef, id: i64, user: i64) -> Domain {
    notices()
        .and(of_record(model, id))
        .and(field("user_id").eq(user))
}
