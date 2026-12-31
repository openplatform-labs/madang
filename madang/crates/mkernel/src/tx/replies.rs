//! Answers to what was sent outside. Every letter goes with an address of its own to answer to, of which only a hash is
//! kept here. An answer that isn't certainly from whom the letter went to is held beside the record, until a person who
//! may write from there decides about it.

use super::Tx;
use super::messages::{Letter, MESSAGE, Way, check};
use crate::domain::field;
use crate::vals;
use crate::vals::Vals;
use crate::value::Value;
use mbase::crypto::{random_bytes, sha256, to_hex};
use mbase::{Error, Res};

const ADDRESS: &str = "mail.address";
const ADDRESS_BYTES: usize = 16;
/// How long an answer to a letter is taken for one.
const DAYS: i64 = 180;
const DAY_SECS: i64 = 86_400;
/// Answers to one letter. Whoever knows an address could fill the memory otherwise.
const MOST: usize = 100;
const MOST_HELD: usize = 20;

/// Why an answer doesn't stand among what was said by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doubt {
    /// The mail server doesn't vouch for the sender.
    Unverified,
    /// It comes from somebody else than the letter went to.
    Stranger,
    /// A machine has written it: nobody is there, or the letter came back.
    Automatic,
    /// After `DAYS`.
    Late,
}

/// What was doubtful about an answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub doubt: Doubt,
    /// Who has put it among what was said nevertheless. Nobody yet if this is empty.
    pub kept_by: String,
}

/// What a person says about an answer that is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decide {
    Keep,
    /// It is deleted here. The mailbox still has it.
    Drop,
}

impl Doubt {
    fn code(self) -> &'static str {
        match self {
            Doubt::Unverified => "unverified",
            Doubt::Stranger => "stranger",
            Doubt::Automatic => "automatic",
            Doubt::Late => "late",
        }
    }

    pub(super) fn read(text: &str) -> Option<Doubt> {
        match text {
            "" => None,
            "stranger" => Some(Doubt::Stranger),
            "automatic" => Some(Doubt::Automatic),
            "late" => Some(Doubt::Late),
            _ => Some(Doubt::Unverified),
        }
    }
}

fn hash(address: &str) -> String {
    to_hex(&sha256(address.as_bytes()))
}

/// The receiver `mail.reply`. The connection's account needs no right to the record: the address says which it is, and
/// nothing of the record goes back but its number.
pub(crate) fn take_reply(tx: &mut Tx, parts: &Vals) -> Res<(String, i64)> {
    let unknown = || Error::Invalid("모르는 답장 주소입니다.".to_string());
    let (now, company) = (tx.now, tx.company);
    let address = field("hash").eq(hash(&parts.text("reply")));
    let Some(address) = tx.sudo(|tx| tx.find(ADDRESS, address))? else {
        return Err(unknown());
    };
    let (letter, until) = tx.sudo(|tx| {
        Ok((
            tx.link(ADDRESS, address, "message_id")?,
            tx.datetime(ADDRESS, address, "until")?,
        ))
    })?;
    let letter = letter.ok_or_else(unknown)?;
    let (model, id, own_company, receiver) = tx.sudo(|tx| {
        Ok((
            tx.text(MESSAGE, letter, "model")?,
            tx.int(MESSAGE, letter, "res_id")?,
            tx.link(MESSAGE, letter, "company_id")?,
            tx.text(MESSAGE, letter, "receiver")?,
        ))
    })?;
    let is_open = tx.reg.has_model(&model) && tx.reg.model(&model)?.talks.is_some();
    if own_company != company || !is_open {
        return Err(unknown());
    }
    let came = Letter {
        way: Way::In,
        other: parts.text("sender"),
        subject: parts.text("subject"),
        body: parts.text("body"),
    };
    check(&came)?;
    let doubt = if parts.flag("is_automatic") {
        Some(Doubt::Automatic)
    } else if !parts.flag("is_verified") {
        Some(Doubt::Unverified)
    } else if !came.other.trim().eq_ignore_ascii_case(receiver.trim()) {
        Some(Doubt::Stranger)
    } else if until.is_none_or(|until| until < now) {
        Some(Doubt::Late)
    } else {
        None
    };
    tx.check_room(letter, doubt.is_some())?;
    let vals = vals! {
        "model" => model.as_str(),
        "res_id" => id,
        "company_id" => own_company,
        "way" => "in",
        "sender" => came.other,
        "subject" => came.subject,
        "body" => came.body,
        "user_id" => tx.uid,
        "date" => now,
        "answers_id" => letter,
        "held" => doubt.map_or(Value::Null, |it| Value::from(it.code())),
    };
    tx.op(|tx| {
        let message = tx.sudo(|tx| tx.create(MESSAGE, vals))?;
        tx.tell_followers(&model, id, "letter", message)?;
        // Whoever has written waits for the answer, and may not follow the record.
        if let Some(writer) = tx.writer_of(letter)?
            && !tx.is_following(&model, id, writer)?
        {
            tx.tell(writer, &model, id, "letter", message)?;
        }
        Ok(())
    })?;
    Ok((model, id))
}

impl Tx<'_> {
    /// A new address for one try to send a letter. An earlier try may have gone too, so its address stays good.
    pub(super) fn new_address(&mut self, message: i64) -> Res<String> {
        let address = to_hex(&random_bytes(ADDRESS_BYTES)?);
        let until = self.now.add_secs(DAYS.saturating_mul(DAY_SECS))?;
        let vals = vals! {
            "message_id" => message,
            "hash" => hash(&address),
            "until" => until,
        };
        self.op(|tx| tx.sudo(|tx| tx.create(ADDRESS, vals)))?;
        Ok(address)
    }

    /// Decides about an answer that is held. For whoever may send from the record.
    pub fn decide_reply(&mut self, model: &str, id: i64, message: i64, how: Decide) -> Res<()> {
        self.check_person()?;
        self.check_sender(model, id)?;
        let held = field("id")
            .eq(message)
            .and(field("model").eq(model))
            .and(field("res_id").eq(id))
            .and(field("company_id").is_in(self.companies.clone()))
            .and(field("held").is_set())
            .and(field("kept_by_id").is_empty());
        if self.sudo(|tx| tx.find(MESSAGE, held))?.is_none() {
            return Err(Error::Invalid(
                "정할 것이 없는 메시지입니다. 화면을 새로 고치십시오.".to_string(),
            ));
        }
        let user = self.uid;
        self.op(|tx| {
            tx.sudo(|tx| match how {
                Decide::Keep => tx.set(MESSAGE, message, "kept_by_id", user),
                Decide::Drop => tx.delete(MESSAGE, &[message]),
            })
        })
    }

    /// What is or was doubtful about a message.
    pub(super) fn held(&mut self, message: i64) -> Res<Option<Held>> {
        self.sudo(|tx| {
            let Some(doubt) = Doubt::read(&tx.text(MESSAGE, message, "held")?) else {
                return Ok(None);
            };
            let kept_by = tx.link_label(MESSAGE, message, "kept_by_id")?;
            Ok(Some(Held { doubt, kept_by }))
        })
    }

    fn check_room(&mut self, letter: i64, is_held: bool) -> Res<()> {
        let all = field("answers_id").eq(letter);
        let open = all
            .clone()
            .and(field("held").is_set())
            .and(field("kept_by_id").is_empty());
        let is_full = self.sudo(|tx| {
            Ok(tx.count(MESSAGE, all)? >= MOST
                || (is_held && tx.count(MESSAGE, open)? >= MOST_HELD))
        })?;
        if is_full {
            return Err(Error::Invalid(
                "이 편지에 온 답장이 너무 많습니다.".to_string(),
            ));
        }
        Ok(())
    }

    /// Who answers for a letter that was sent.
    fn writer_of(&mut self, letter: i64) -> Res<Option<i64>> {
        self.sudo(
            |tx| match tx.find("mail.outbox", field("message_id").eq(letter))? {
                Some(no) => tx.link("mail.outbox", no, "user_id"),
                None => Ok(None),
            },
        )
    }
}
