//! What a machine has written because somebody asked for it. It gets only what an administrator has said may leave and what
//! whoever asks may see at that moment. What comes back is a text that only this person sees, and nothing else happens.

use super::Tx;
use super::history::of_record;
use super::messages::{Way, is_line, is_text};
use super::outbox::MARK_BYTES;
use crate::def::registry::ModelDef;
use crate::domain::{Domain, field};
use crate::vals;
use mbase::crypto::{random_bytes, same_bytes, to_hex};
use mbase::{DateTime, Error, Res};
use std::collections::BTreeSet;

const MODEL: &str = "mail.draft";
const ALLOWED: &str = "ir.outgoing";
/// The one task of a connection that writes them. It has no other.
pub(crate) const DRAFTS: &str = "draft/text";
/// How long the machine may take. After that somebody else may try.
const LEASE_SECS: i64 = 300;
const MAX_TRIES: i64 = 3;
/// In characters.
const MAX_ASK: usize = 2000;
const MAX_BODY: usize = 16_000;
const MAX_REASON: usize = 200;
const MAX_LETTER: usize = 8000;
/// The last ones of a record.
const MAX_LETTERS: usize = 5;
/// Of one user: how many may wait, and how many stay at a record.
const MAX_WAITING: usize = 5;
const MAX_KEPT: usize = 5;

/// What the machine gets.
#[derive(Debug, Clone, PartialEq)]
pub struct Order {
    pub no: i64,
    pub mark: String,
    /// Which try this is, counted from 1.
    pub attempt: i64,
    pub until: DateTime,
    pub ask: String,
    pub goods: Goods,
}

/// What may leave of a record, as people read it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Goods {
    /// As `(label, text)`.
    pub fields: Vec<(String, String)>,
    pub letters: Vec<Told>,
}

/// A letter without who the other is.
#[derive(Debug, Clone, PartialEq)]
pub struct Told {
    pub way: Way,
    pub at: Option<DateTime>,
    pub subject: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Written {
    Done(String),
    /// Why, in a line, and whether another try would be of no use.
    Failed(String, bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftState {
    Waiting,
    Done,
    Failed,
}

/// A draft as the one who has asked for it sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct DraftText {
    pub id: i64,
    pub at: Option<DateTime>,
    pub ask: String,
    pub state: DraftState,
    pub text: String,
    pub reason: String,
    /// What it was written from.
    pub basis: String,
}

impl Goods {
    fn basis(&self) -> String {
        let mut names: Vec<String> = self.fields.iter().map(|(label, _)| label.clone()).collect();
        if !self.letters.is_empty() {
            names.push(format!("바깥 대화 {}건", self.letters.len()));
        }
        names.join(", ")
    }
}

/// What has been allowed for a model.
struct Allowed<'a> {
    fields: Vec<&'a str>,
    has_letters: bool,
}

impl<'a> Tx<'a> {
    /// The names of what would leave if the user asked for a draft now. Nothing if they can't ask.
    pub fn draft_goods(&mut self, model: &str, id: i64) -> Res<Option<Vec<String>>> {
        let known = self.reg.model(model)?;
        self.check_present(known, id)?;
        let Some(allowed) = self.allowed(known)? else {
            return Ok(None);
        };
        let company = match self.company_of(known, id) {
            Ok(company) => company,
            Err(Error::Access(_) | Error::Invalid(_)) => return Ok(None),
            Err(error) => return Err(error),
        };
        if !self.has_drafter(company)? {
            return Ok(None);
        }
        let mut names = Vec::new();
        for name in allowed.fields {
            names.push(self.reg.field(model, name)?.label.clone());
        }
        if allowed.has_letters {
            names.push(format!("바깥 대화의 글 {MAX_LETTERS}건까지"));
        }
        Ok(Some(names))
    }

    /// Asks for a draft about a record that the user may read.
    pub fn ask_draft(&mut self, model: &str, id: i64, ask: &str) -> Res<i64> {
        self.check_person()?;
        let ask = ask.trim();
        if ask.is_empty() || ask.chars().count() > MAX_ASK || !is_text(ask) {
            return Err(Error::Invalid(format!(
                "부탁할 말은 {MAX_ASK}자까지의 글이어야 합니다."
            )));
        }
        if self.draft_goods(model, id)?.is_none() {
            return Err(Error::Invalid(
                "이 문서에서는 초안을 부탁할 수 없습니다.".to_string(),
            ));
        }
        let known = self.reg.model(model)?;
        let (user, now) = (self.uid, self.now);
        let company = self.company_of(known, id)?;
        let waiting = field("user_id").eq(user).and(is_waiting());
        if self.sudo(|tx| tx.count(MODEL, waiting))? >= MAX_WAITING {
            return Err(Error::Invalid(format!(
                "아직 오지 않은 초안이 {MAX_WAITING}개입니다. 온 뒤에 다시 부탁하십시오."
            )));
        }
        let vals = vals! {
            "model" => model,
            "res_id" => id,
            "company_id" => company,
            "user_id" => user,
            "ask" => ask,
            "state" => "waiting",
            "mark" => to_hex(&random_bytes(MARK_BYTES)?),
            "date" => now,
            "not_before" => now,
        };
        let over = of_record(known, id)
            .and(field("user_id").eq(user))
            .and(is_waiting().negate());
        self.op(|tx| {
            tx.sudo(|tx| {
                let old = tx.search(MODEL, over)?;
                if let Some(old) = old.get(MAX_KEPT.saturating_sub(1)..)
                    && !old.is_empty()
                {
                    tx.delete(MODEL, old)?;
                }
                tx.create(MODEL, vals)
            })
        })
    }

    /// The user's own about a record that they may read, the latest first. Nobody else sees them: another may not see all
    /// that they were written from.
    pub fn drafts(&mut self, model: &str, id: i64) -> Res<Vec<DraftText>> {
        let known = self.reg.model(model)?;
        self.check_present(known, id)?;
        let own = of_record(known, id).and(field("user_id").eq(self.uid));
        self.sudo(|tx| {
            let mut found = Vec::new();
            for id in tx.search(MODEL, own)? {
                found.push(DraftText {
                    id,
                    at: tx.datetime(MODEL, id, "date")?,
                    ask: tx.text(MODEL, id, "ask")?,
                    state: match tx.text(MODEL, id, "state")?.as_str() {
                        "done" => DraftState::Done,
                        "failed" => DraftState::Failed,
                        _ => DraftState::Waiting,
                    },
                    text: tx.text(MODEL, id, "body")?,
                    reason: tx.text(MODEL, id, "reason")?,
                    basis: tx.text(MODEL, id, "basis")?,
                });
            }
            Ok(found)
        })
    }

    /// Deletes one of the user's own, also one that hasn't come yet.
    pub fn drop_draft(&mut self, model: &str, id: i64, draft: i64) -> Res<()> {
        let known = self.reg.model(model)?;
        self.check_present(known, id)?;
        let own = of_record(known, id)
            .and(field("user_id").eq(self.uid))
            .and(field("id").eq(draft));
        if self.sudo(|tx| tx.find(MODEL, own))?.is_none() {
            return Err(Error::NotFound("찾는 초안이 없습니다.".to_string()));
        }
        self.op(|tx| tx.sudo(|tx| tx.delete(MODEL, &[draft])))
    }

    /// Hands the oldest order to the connection. What goes with it is read now, with the rights that whoever asked has now.
    pub fn take_draft(&mut self, connection: i64) -> Res<Option<Order>> {
        self.check_drafter(connection)?;
        self.note_seen(connection)?;
        let Some(company) = self.company else {
            return Ok(None);
        };
        self.give_up_drafts(company)?;
        let waiting = field("state")
            .eq("waiting")
            .and(field("company_id").eq(company))
            .and(field("not_before").le(self.now));
        let mut waiting = self.sudo(|tx| tx.search(MODEL, waiting))?;
        waiting.sort_unstable();
        for no in waiting {
            let Some(goods) = self.goods_of(no, company)? else {
                self.end(no, "failed", "이제 보낼 수 있는 것이 없습니다.")?;
                continue;
            };
            let until = self.now.add_secs(LEASE_SECS)?;
            let (now, basis) = (self.now, goods.basis());
            return self.op(|tx| {
                tx.sudo(|tx| {
                    let attempt = tx.int(MODEL, no, "tries")?.saturating_add(1);
                    let vals = vals! {
                        "state" => "taken",
                        "connection_id" => connection,
                        "tries" => attempt,
                        "taken" => now,
                        "basis" => basis,
                    };
                    tx.write(MODEL, &[no], vals)?;
                    Ok(Some(Order {
                        no,
                        mark: tx.text(MODEL, no, "mark")?,
                        attempt,
                        until,
                        ask: tx.text(MODEL, no, "ask")?,
                        goods,
                    }))
                })
            });
        }
        Ok(None)
    }

    /// Notes what came of an order, any number of times. `false` if it isn't in the hands of the connection. Whatever the
    /// text says, it becomes a text and nothing more.
    pub fn end_draft(
        &mut self,
        connection: i64,
        (no, mark, attempt): (i64, &str, i64),
        written: &Written,
    ) -> Res<bool> {
        self.check_drafter(connection)?;
        check(written)?;
        let own = field("id")
            .eq(no)
            .and(field("connection_id").eq(connection))
            .and(field("tries").eq(attempt));
        let state = self.sudo(|tx| {
            if tx.find(MODEL, own)?.is_none() {
                return Ok(None);
            }
            let known = tx.text(MODEL, no, "mark")?;
            let is_same = same_bytes(known.as_bytes(), mark.as_bytes());
            let state = tx.text(MODEL, no, "state")?;
            Ok(is_same.then_some(state))
        })?;
        match state.as_deref() {
            Some("taken") => {}
            // The answer to the same call was lost.
            Some("done") => return Ok(matches!(written, Written::Done(_))),
            Some(_) => return Ok(matches!(written, Written::Failed(..))),
            None => return Ok(false),
        }
        match written {
            Written::Done(text) => {
                let vals = vals! { "state" => "done", "body" => text.trim(), "reason" => "" };
                self.op(|tx| tx.sudo(|tx| tx.write(MODEL, &[no], vals)))?;
                self.tell_of_draft(no)?;
            }
            Written::Failed(why, is_final) if *is_final || attempt >= MAX_TRIES => {
                self.end(no, "failed", why)?;
            }
            Written::Failed(why, _) => {
                let next = self.now.add_secs(attempt.saturating_mul(60))?;
                let vals =
                    vals! { "state" => "waiting", "not_before" => next, "reason" => why.as_str() };
                self.op(|tx| tx.sudo(|tx| tx.write(MODEL, &[no], vals)))?;
            }
        }
        Ok(true)
    }

    /// Whether a draft that the user was told of has been written. Nothing if it is gone or somebody else's.
    pub(super) fn is_written(&mut self, draft: i64) -> Res<Option<bool>> {
        let own = field("id").eq(draft).and(field("user_id").eq(self.uid));
        self.sudo(|tx| {
            if tx.find(MODEL, own)?.is_none() {
                return Ok(None);
            }
            Ok(match tx.text(MODEL, draft, "state")?.as_str() {
                "done" => Some(true),
                "failed" => Some(false),
                _ => None,
            })
        })
    }

    /// Whether the connection writes drafts. Then it does nothing else.
    pub(super) fn is_drafter(&mut self, connection: i64) -> Res<bool> {
        let own = field("id")
            .eq(connection)
            .and(field("task_ids.name").eq(DRAFTS));
        self.sudo(|tx| Ok(tx.find("ir.connection", own)?.is_some()))
    }

    /// After an old backup was put back. Whoever asked may ask again.
    pub(super) fn end_open_drafts(&mut self) -> Res<()> {
        for no in self.sudo(|tx| tx.search(MODEL, is_waiting()))? {
            self.end(no, "failed", "백업을 되돌렸습니다. 다시 부탁하십시오.")?;
        }
        Ok(())
    }

    pub(super) fn drop_drafts(&mut self, model: &ModelDef, ids: &BTreeSet<i64>) -> Res<()> {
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

    fn check_drafter(&mut self, connection: i64) -> Res<()> {
        if self
            .tasks_of(connection, "draft/")?
            .iter()
            .any(|it| it == "text")
        {
            return Ok(());
        }
        Err(Error::Access(
            "이 연결에 허락하지 않은 일입니다.".to_string(),
        ))
    }

    fn has_drafter(&mut self, company: i64) -> Res<bool> {
        let ready = field("company_id")
            .eq(company)
            .and(field("token_made").is_set())
            .and(field("task_ids.name").eq(DRAFTS));
        self.sudo(|tx| Ok(tx.find("ir.connection", ready)?.is_some()))
    }

    /// What may leave of this model and the user may see. Nothing if that is nothing.
    fn allowed(&mut self, model: &'a ModelDef) -> Res<Option<Allowed<'a>>> {
        let rules = field("model").eq(model.name.as_str());
        let (mut names, mut has_letters) = (BTreeSet::new(), false);
        for rule in self.sudo(|tx| tx.search(ALLOWED, rules))? {
            match self.sudo(|tx| tx.text(ALLOWED, rule, "what"))?.as_str() {
                "letters" => has_letters = true,
                _ => {
                    names.insert(self.sudo(|tx| tx.text(ALLOWED, rule, "field"))?);
                }
            }
        }
        let mut fields = Vec::new();
        for field in &model.fields {
            let def = self.reg.def(*field)?;
            if names.contains(&def.name) && may_leave(def) && self.check_field(def).is_ok() {
                fields.push(def.name.as_str());
            }
        }
        has_letters = has_letters && self.may_see_messages(&model.name)?;
        Ok((has_letters || !fields.is_empty()).then_some(Allowed {
            fields,
            has_letters,
        }))
    }

    fn goods_of(&mut self, no: i64, company: i64) -> Res<Option<Goods>> {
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
        let known = self.reg.model(&model)?;
        let goods = self.as_user(user, Some(company), |tx| {
            // Whoever asks may work in more companies, but the machine works for this one.
            tx.companies = vec![company];
            tx.forget();
            tx.goods(known, id)
        });
        match goods {
            Err(Error::Access(_) | Error::NotFound(_)) => Ok(None),
            found => found,
        }
    }

    fn goods(&mut self, model: &'a ModelDef, id: i64) -> Res<Option<Goods>> {
        self.check_present(model, id)?;
        // Not every model has rights that ask for the company.
        self.company_of(model, id)?;
        let Some(allowed) = self.allowed(model)? else {
            return Ok(None);
        };
        let mut goods = Goods::default();
        for name in allowed.fields {
            let def = self.reg.field(&model.name, name)?;
            let value = self.get(&model.name, id, name)?;
            let text = self.shown(def, &value)?;
            if !text.trim().is_empty() {
                goods.fields.push((def.label.clone(), text));
            }
        }
        if allowed.has_letters {
            for message in self.messages(&model.name, id, usize::MAX)? {
                if goods.letters.len() >= MAX_LETTERS {
                    break;
                }
                // Nobody has said yet that it belongs to the record.
                if message.held.is_some_and(|it| it.kept_by.is_empty()) {
                    continue;
                }
                goods.letters.push(Told {
                    way: message.letter.way,
                    at: message.at,
                    subject: message.letter.subject,
                    body: message.letter.body.chars().take(MAX_LETTER).collect(),
                });
            }
        }
        Ok(Some(goods))
    }

    /// There is no clock that would do this at the right moment, so it is done when somebody comes.
    fn give_up_drafts(&mut self, company: i64) -> Res<()> {
        let since = self.now.add_secs(LEASE_SECS.saturating_neg())?;
        let late = field("state")
            .eq("taken")
            .and(field("company_id").eq(company))
            .and(field("taken").le(since));
        for no in self.sudo(|tx| tx.search(MODEL, late))? {
            if self.sudo(|tx| tx.int(MODEL, no, "tries"))? >= MAX_TRIES {
                self.end(no, "failed", "연결 프로그램이 답하지 않았습니다.")?;
            } else {
                self.op(|tx| tx.sudo(|tx| tx.set(MODEL, no, "state", "waiting")))?;
            }
        }
        Ok(())
    }

    fn end(&mut self, no: i64, state: &str, why: &str) -> Res<()> {
        let vals = vals! { "state" => state, "reason" => why };
        self.op(|tx| tx.sudo(|tx| tx.write(MODEL, &[no], vals)))?;
        self.tell_of_draft(no)
    }

    fn tell_of_draft(&mut self, no: i64) -> Res<()> {
        let (model, id, user) = self.sudo(|tx| {
            Ok((
                tx.text(MODEL, no, "model")?,
                tx.int(MODEL, no, "res_id")?,
                tx.link(MODEL, no, "user_id")?,
            ))
        })?;
        match user {
            Some(user) if self.reg.has_model(&model) => {
                self.op(|tx| tx.tell(user, &model, id, "draft", no))
            }
            _ => Ok(()),
        }
    }
}

fn is_waiting() -> Domain {
    field("state").eq("waiting").or(field("state").eq("taken"))
}

/// Whether an administrator could allow it at all. A list has what lies in other records, with rights of their own.
pub(crate) fn may_leave(def: &crate::def::registry::FieldDef) -> bool {
    let is_nobodys = def.groups.as_ref().is_some_and(Vec::is_empty);
    !is_nobodys && !def.kind.is_x2many() && def.name != "id"
}

fn check(written: &Written) -> Res<()> {
    let is_fine = match written {
        Written::Done(text) => {
            !text.trim().is_empty() && text.chars().count() <= MAX_BODY && is_text(text)
        }
        Written::Failed(why, _) => is_line(why) && why.chars().count() <= MAX_REASON,
    };
    if is_fine {
        return Ok(());
    }
    Err(Error::Invalid(format!(
        "초안은 {MAX_BODY}자까지의 글, 'reason'은 {MAX_REASON}자까지의 한 줄이어야 합니다."
    )))
}
