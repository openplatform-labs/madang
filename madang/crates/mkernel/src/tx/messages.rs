//! What is said with people outside about a record. The notes of its history are kept elsewhere and never come here.

use super::Tx;
use super::history::of_record;
use super::outbox::Sending;
use super::replies::Held;
use crate::def::registry::ModelDef;
use crate::def::spec::Talks;
use crate::domain::field;
use crate::vals;
use mbase::{DateTime, Error, Res};
use std::collections::BTreeSet;

pub(super) const MESSAGE: &str = "mail.message";
/// In characters, as in a mail.
pub(super) const MAX_LINE: usize = 998;
/// In bytes. All records are in the memory.
pub(super) const MAX_BODY: usize = 65_536;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// From outside.
    In,
    /// To somebody outside.
    Out,
}

/// What `Tx::add_message` keeps.
#[derive(Debug, Clone, PartialEq)]
pub struct Letter {
    pub way: Way,
    /// Whoever is outside: who sent it, or who gets it.
    pub other: String,
    pub subject: String,
    pub body: String,
}

/// One message as its reader sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub id: i64,
    pub at: Option<DateTime>,
    /// Who wrote it here, or which connection received it.
    pub user: String,
    pub letter: Letter,
    /// Nothing for what came from outside.
    pub sending: Option<Sending>,
    /// An answer that was doubtful. As long as nobody has kept it, only those get it who may decide about it.
    pub held: Option<Held>,
}

impl Tx<'_> {
    /// Keeps a message with a record that the user may read. One to the outside waits for a connection from then on, and is
    /// always sent with the user's own rights, also within `sudo`. Only a `Receiver` or `sudo` may say that something came
    /// from outside.
    pub fn add_message(&mut self, model: &str, id: i64, letter: &Letter) -> Res<i64> {
        let known = self.reg.model(model)?;
        talks_of(known)?;
        check(letter)?;
        self.check_present(known, id)?;
        let company = self.company_of(known, id)?;
        match letter.way {
            Way::In if self.sudo || self.receiving => {}
            Way::In => {
                return Err(Error::Access(
                    "바깥에서 온 것으로 적을 수 없습니다.".to_string(),
                ));
            }
            Way::Out => {
                self.check_person()?;
                self.check_way_out(known, id, company)?;
            }
        }
        let (way, end) = match letter.way {
            Way::In => ("in", "sender"),
            Way::Out => ("out", "receiver"),
        };
        let vals = vals! {
            "model" => model,
            "res_id" => id,
            "company_id" => company,
            "way" => way,
            end => letter.other.as_str(),
            "subject" => letter.subject.as_str(),
            "body" => letter.body.as_str(),
            "user_id" => self.uid,
            "date" => self.now,
        };
        self.op(|tx| {
            let message = tx.sudo(|tx| tx.create(MESSAGE, vals))?;
            if letter.way == Way::Out {
                tx.queue(message, company)?;
            }
            tx.tell_followers(model, id, "letter", message)?;
            Ok(message)
        })
    }

    /// Whether the user could send something from this record now. To ask before they write it.
    pub fn check_sending(&mut self, model: &str, id: i64) -> Res<()> {
        let known = self.reg.model(model)?;
        self.check_present(known, id)?;
        let company = self.company_of(known, id)?;
        self.check_way_out(known, id, company)
    }

    fn check_way_out(&mut self, known: &ModelDef, id: i64, company: i64) -> Res<()> {
        let user = self.uid;
        self.as_user(user, Some(company), |tx| tx.check_sender(&known.name, id))?;
        if self.has_carrier(company, &known.name)? {
            return Ok(());
        }
        Err(Error::Invalid(format!(
            "'{}'의 말을 바깥으로 보낼 연결이 없습니다. 관리자가 연결을 만들어야 합니다.",
            known.label
        )))
    }

    /// The last messages about a record, the newest first. What was said for a company that isn't one of the user's is
    /// left out, also with a record that all companies share.
    pub fn messages(&mut self, model: &str, id: i64, limit: usize) -> Res<Vec<Message>> {
        let known = self.reg.model(model)?;
        let talks = talks_of(known)?;
        self.check_present(known, id)?;
        if !self.is_reader(talks)? {
            return Err(Error::Access(format!(
                "'{}'의 바깥 대화를 볼 권한이 없습니다.",
                known.label
            )));
        }
        let mut wanted = of_record(known, id);
        if !self.sudo {
            wanted = wanted.and(field("company_id").is_in(self.companies.clone()));
        }
        if !self.is_in_one(&talks.senders)? {
            wanted = wanted.and(field("held").is_empty().or(field("kept_by_id").is_set()));
        }
        self.sudo(|tx| {
            let mut found = Vec::new();
            for id in tx.search(MESSAGE, wanted)?.into_iter().take(limit) {
                found.push(tx.message(id)?);
            }
            Ok(found)
        })
    }

    /// Whether the user may read what is said about some records of this model. A screen leaves it out otherwise.
    pub fn may_see_messages(&mut self, model: &str) -> Res<bool> {
        match &self.reg.model(model)?.talks {
            Some(talks) => self.is_reader(talks),
            None => Ok(false),
        }
    }

    /// Whether the user may also write to people outside.
    pub fn may_send_messages(&mut self, model: &str) -> Res<bool> {
        match &self.reg.model(model)?.talks {
            Some(talks) => Ok(self.is_reader(talks)? && self.is_in_one(&talks.senders)?),
            None => Ok(false),
        }
    }

    /// The user may read the record and what is said about it, and may write to people outside.
    pub(super) fn check_sender(&mut self, model: &str, id: i64) -> Res<()> {
        let known = self.reg.model(model)?;
        let talks = talks_of(known)?;
        self.check_present(known, id)?;
        if self.is_reader(talks)? && self.is_in_one(&talks.senders)? {
            return Ok(());
        }
        Err(Error::Access(format!(
            "'{}'에서 바깥으로 보낼 권한이 없습니다.",
            known.label
        )))
    }

    fn message(&mut self, id: i64) -> Res<Message> {
        let model = MESSAGE;
        let (way, end) = match self.text(model, id, "way")?.as_str() {
            "in" => (Way::In, "sender"),
            _ => (Way::Out, "receiver"),
        };
        Ok(Message {
            id,
            at: self.datetime(model, id, "date")?,
            user: self.link_label(model, id, "user_id")?,
            letter: Letter {
                way,
                other: self.text(model, id, end)?,
                subject: self.text(model, id, "subject")?,
                body: self.text(model, id, "body")?,
            },
            sending: self.sending_of(id)?,
            held: self.held(id)?,
        })
    }

    pub(super) fn is_reader(&mut self, talks: &Talks) -> Res<bool> {
        self.is_in_one(&talks.readers)
    }

    pub(super) fn is_in_one(&mut self, groups: &[String]) -> Res<bool> {
        if self.sudo {
            return Ok(true);
        }
        for group in groups {
            if self.has_group(group)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The company of the record, or the one that the user works in if all companies share it.
    pub(super) fn company_of(&mut self, model: &ModelDef, id: i64) -> Res<i64> {
        let company = self
            .own_company(model, id)?
            .or(self.company)
            .ok_or_else(|| Error::Invalid("어느 회사의 대화인지 정해야 합니다.".to_string()))?;
        if !self.sudo && !self.companies.contains(&company) {
            return Err(Error::Access(
                "다른 회사의 문서에서는 바깥으로 보낼 수 없습니다.".to_string(),
            ));
        }
        Ok(company)
    }

    /// Nothing if all companies share the record.
    pub(super) fn own_company(&mut self, model: &ModelDef, id: i64) -> Res<Option<i64>> {
        let Some(company) = model.company else {
            return Ok(None);
        };
        let name = &self.reg.def(company)?.name;
        self.sudo(|tx| tx.link(&model.name, id, name))
    }

    pub(super) fn drop_messages(&mut self, model: &ModelDef, ids: &BTreeSet<i64>) -> Res<()> {
        self.sudo(|tx| {
            for id in ids {
                let messages = tx.search(MESSAGE, of_record(model, *id))?;
                tx.delete(MESSAGE, &messages)?;
            }
            Ok(())
        })
    }
}

fn talks_of(model: &ModelDef) -> Res<&Talks> {
    model.talks.as_ref().ok_or_else(|| {
        Error::Bug(format!(
            "{} talks to nobody outside, declare it talks_for()",
            model.name
        ))
    })
}

/// A line that ends early would become another header of a mail.
pub(super) fn check(letter: &Letter) -> Res<()> {
    let refuse = |text: &str| Err(Error::Invalid(text.to_string()));
    if letter.other.trim().is_empty() {
        return refuse("바깥의 상대를 적으십시오.");
    }
    for line in [&letter.other, &letter.subject] {
        if !is_line(line) {
            return refuse("상대와 제목은 998자까지의 한 줄이어야 합니다.");
        }
    }
    if letter.body.len() > MAX_BODY || !is_text(&letter.body) {
        return refuse("내용은 64 KiB까지의 글이어야 합니다.");
    }
    Ok(())
}

pub(super) fn is_line(text: &str) -> bool {
    text.chars().count() <= MAX_LINE && !text.chars().any(|it| it.is_control())
}

pub(super) fn is_text(text: &str) -> bool {
    let is_odd = |it: char| it.is_control() && it != '\n' && it != '\t';
    !text.chars().any(is_odd)
}
