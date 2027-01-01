//! What a company has added to its documents. Who may read a document reads these values too, and who may change it
//! changes them; they have no rights of their own. Names and values of another company are nowhere, not even in an error.

use super::Tx;
use super::history::of_record;
use crate::def::registry::ModelDef;
use crate::def::rules::Access;
use crate::domain::{Domain, field};
use crate::vals;
use crate::vals::{Cmd, Vals};
use crate::value::Value;
use mbase::{Date, Dec, Error, Res};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const EXTRA: &str = "ir.extra";
pub(crate) const EXTRA_OPTION: &str = "ir.extra.option";
pub(crate) const EXTRA_VALUE: &str = "ir.extra.value";
/// In characters.
const MAX_TEXT: usize = 1_000;
/// Before the id, in the history of a document. No field of a program is called so.
const NAMED: &str = "extra-";

/// Something that a company has added to the documents of a model.
#[derive(Debug, Clone, PartialEq)]
pub struct Extra {
    pub id: i64,
    pub name: String,
    pub kind: ExtraKind,
    /// Whether lists have a column for it.
    pub in_list: bool,
    pub company: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExtraKind {
    Text,
    Number,
    Date,
    /// The ids of the options with their names, in their order. A value is a `Value::Ref` to one of them.
    Choice(Vec<(i64, String)>),
}

/// What a list asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtraTest {
    Is(i64),
    Filled,
    Empty,
}

impl Extra {
    pub fn options(&self) -> &[(i64, String)] {
        match &self.kind {
            ExtraKind::Choice(options) => options.as_slice(),
            _ => &[],
        }
    }

    /// The field of `ir.extra.value` that has the value.
    fn column(&self) -> &'static str {
        match self.kind {
            ExtraKind::Text => "text",
            ExtraKind::Number => "number",
            ExtraKind::Date => "day",
            ExtraKind::Choice(_) => "option_id",
        }
    }

    /// As the value is kept.
    fn accept(&self, value: Value) -> Res<Value> {
        let refuse = |text: String| Err(Error::Invalid(format!("'{}': {text}", self.name)));
        match (&self.kind, value) {
            (_, Value::Null) => Ok(Value::Null),
            (ExtraKind::Text, Value::Text(text)) => {
                let text = text.trim();
                if text.chars().count() > MAX_TEXT || text.chars().any(|it| it.is_control()) {
                    return refuse(format!("{MAX_TEXT}자까지의 한 줄로 적으십시오."));
                }
                Ok(match text {
                    "" => Value::Null,
                    text => Value::Text(text.to_string()),
                })
            }
            (ExtraKind::Number, Value::Dec(number)) => Ok(Value::Dec(number)),
            (ExtraKind::Date, Value::Date(day)) => Ok(Value::Date(day)),
            (ExtraKind::Choice(options), Value::Ref(id)) => {
                match options.iter().any(|(known, _)| *known == id) {
                    true => Ok(Value::Ref(id)),
                    false => refuse("없는 선택지입니다.".to_string()),
                }
            }
            _ => refuse("이 항목에 적을 수 없는 값입니다.".to_string()),
        }
    }
}

impl Tx<'_> {
    /// All that the companies in which the user works have added and not hidden, in the order of each company. Nothing
    /// for who may not read such documents.
    pub fn extras(&mut self, model: &str) -> Res<Vec<Extra>> {
        if !self.reg.takes_extras(model) || !self.may(model, Access::Read)? {
            return Ok(Vec::new());
        }
        let companies = self.companies.clone();
        self.extras_in(model, &companies)
    }

    /// Those of the company of a document, or for a new one those of the company that the user works in now.
    pub fn extras_of(&mut self, model: &str, id: Option<i64>) -> Res<Vec<Extra>> {
        let Some(id) = id else {
            let company = self.company;
            let mut found = self.extras(model)?;
            found.retain(|extra| Some(extra.company) == company);
            return Ok(found);
        };
        let known = self.reg.model(model)?;
        self.check_present(known, id)?;
        match self.extra_company(model, id)? {
            Some(company) => self.extras_in(model, &[company]),
            None => Ok(Vec::new()),
        }
    }

    fn extra_company(&mut self, model: &str, id: i64) -> Res<Option<i64>> {
        match self.reg.extras.get(model) {
            Some(place) => self.sudo(|tx| tx.link(model, id, &place.company)),
            None => Ok(None),
        }
    }

    fn extras_in(&mut self, model: &str, companies: &[i64]) -> Res<Vec<Extra>> {
        let shown = field("model")
            .eq(model)
            .and(field("is_hidden").eq(false))
            .and(field("company_id").is_in(companies));
        self.sudo(|tx| {
            let mut found = Vec::new();
            for id in tx.search(EXTRA, shown)? {
                found.push(tx.extra(id)?);
            }
            Ok(found)
        })
    }

    fn extra(&mut self, id: i64) -> Res<Extra> {
        Ok(Extra {
            id,
            name: self.text(EXTRA, id, "name")?,
            kind: match self.text(EXTRA, id, "kind")?.as_str() {
                "number" => ExtraKind::Number,
                "date" => ExtraKind::Date,
                "choice" => {
                    let mut options = Vec::new();
                    for option in self.search(EXTRA_OPTION, field("extra_id").eq(id))? {
                        options.push((option, self.text(EXTRA_OPTION, option, "name")?));
                    }
                    ExtraKind::Choice(options)
                }
                _ => ExtraKind::Text,
            },
            in_list: self.flag(EXTRA, id, "in_list")?,
            company: self.link(EXTRA, id, "company_id")?.unwrap_or_default(),
        })
    }

    /// What these documents have there, in their order. The user has to be allowed to read them all.
    pub fn extra_values(&mut self, model: &str, extra: &Extra, ids: &[i64]) -> Res<Vec<Value>> {
        let known = self.reg.model(model)?;
        self.check_records(known.no, ids, Access::Read)?;
        let of_these = field("extra_id")
            .eq(extra.id)
            .and(field("res_id").is_in(ids))
            .and(field("model").eq(model));
        let found = self.sudo(|tx| {
            let rows = tx.search(EXTRA_VALUE, of_these)?;
            tx.read(EXTRA_VALUE, &rows, &["res_id", extra.column()])
        })?;
        let mut values = BTreeMap::new();
        for row in found {
            let mut row = row.into_iter();
            if let (Some(Value::Int(id)), Some(value)) = (row.next(), row.next()) {
                values.insert(id, value);
            }
        }
        Ok(ids
            .iter()
            .map(|id| values.remove(id).unwrap_or_default())
            .collect())
    }

    /// Writes some of them for one document. Who changes one of them changes the document: whoever had it open learns of
    /// it, and its history says which, but not what was in it, so that it is gone once the whole is erased.
    pub fn set_extras(&mut self, model: &str, id: i64, values: Vec<(i64, Value)>) -> Res<()> {
        if values.is_empty() {
            return Ok(());
        }
        let known = self.reg.model(model)?;
        let offered = self.extras_of(model, Some(id))?;
        // Who has just made it may fill it, also without the right to change it later.
        if !self.work.created.contains(&(known.no, id)) {
            self.check_records(known.no, &[id], Access::Update)?;
        }
        let mut accepted = Vec::new();
        for (extra, value) in values {
            let extra = offered.iter().find(|it| it.id == extra);
            let extra = extra.ok_or_else(|| {
                Error::Invalid("이 문서에는 없는 항목입니다. 화면을 새로 여십시오.".to_string())
            })?;
            accepted.push((extra, extra.accept(value)?));
        }
        self.op(|tx| {
            let mut changed = Vec::new();
            for (extra, value) in accepted {
                if tx.sudo(|tx| tx.put_extra(model, id, extra, value))? {
                    changed.push(extra.id);
                }
            }
            if changed.is_empty() {
                return Ok(());
            }
            tx.stamp(known, BTreeSet::from([id]))?;
            // A new document has no history before its first day.
            if known.logged && !tx.work.created.contains(&(known.no, id)) {
                tx.sudo(|tx| tx.note_extras(model, id, &changed))?;
            }
            Ok(())
        })
    }

    fn put_extra(&mut self, model: &str, id: i64, extra: &Extra, value: Value) -> Res<bool> {
        let place = field("extra_id")
            .eq(extra.id)
            .and(field("res_id").eq(id))
            .and(field("model").eq(model));
        let found = self.find(EXTRA_VALUE, place)?;
        let column = extra.column();
        let old = match found {
            Some(row) => self.get(EXTRA_VALUE, row, column)?,
            None => Value::Null,
        };
        if old == value {
            return Ok(false);
        }
        match found {
            Some(row) if value == Value::Null => self.delete(EXTRA_VALUE, &[row])?,
            Some(row) => self.set(EXTRA_VALUE, row, column, value)?,
            None => {
                let vals = vals! { "extra_id" => extra.id, "model" => model, "res_id" => id };
                self.create(EXTRA_VALUE, vals.set(column, value))?;
            }
        }
        Ok(true)
    }

    fn note_extras(&mut self, model: &str, id: i64, changed: &[i64]) -> Res<()> {
        let line =
            |extra: &i64| Cmd::Create(Vals::new().set("field", format!("{NAMED}{extra}").as_str()));
        let changes: Vec<Cmd> = changed.iter().map(line).collect();
        let entry = self.add_entry(model, id, "extra", vals! { "change_ids" => changes })?;
        self.tell_followers(model, id, "log", entry)
    }

    /// The name of what a line of a history is about. Nothing if it is a field of the program, or erased by now.
    pub(super) fn extra_named(&mut self, name: &str) -> Res<Option<String>> {
        let Some(id) = name.strip_prefix(NAMED).and_then(|it| it.parse().ok()) else {
            return Ok(None);
        };
        if !self.exists(EXTRA, id)? {
            return Ok(None);
        }
        self.sudo(|tx| tx.text(EXTRA, id, "name")).map(Some)
    }

    /// The documents that fit, for the condition of a list. It names them by their ids, since no field leads to what
    /// was added. Who searches with it still finds only what they may read.
    pub fn extra_domain(&mut self, model: &str, extra: &Extra, test: ExtraTest) -> Res<Domain> {
        let mut with = field("extra_id").eq(extra.id).and(field("model").eq(model));
        if let ExtraTest::Is(option) = test {
            with = with.and(field("option_id").eq(option));
        }
        let found = self.extra_owners(with)?;
        if test != ExtraTest::Empty {
            return Ok(found);
        }
        // What belongs to other companies has no such thing, which isn't the same as having none in it.
        let Some(place) = self.reg.extras.get(model) else {
            return Ok(Domain::Nothing);
        };
        let here = field(&place.company).eq(extra.company).trusted();
        Ok(here.and(found.negate()))
    }

    /// The documents that have this word in one of these: as a part of a text or of the name of an option, or as the
    /// whole number or day.
    pub fn extra_words(&mut self, model: &str, extras: &[Extra], word: &str) -> Res<Domain> {
        let ids = |wanted: fn(&ExtraKind) -> bool| -> Vec<i64> {
            let fitting = extras.iter().filter(|extra| wanted(&extra.kind));
            fitting.map(|extra| extra.id).collect()
        };
        let mut any = Domain::Nothing;
        let texts = ids(|kind| *kind == ExtraKind::Text);
        if !texts.is_empty() {
            let has = field("text").contains(word);
            any = any.or(field("extra_id").is_in(texts).and(has));
        }
        let numbers = ids(|kind| *kind == ExtraKind::Number);
        if let Ok(number) = Dec::parse(&word.replace(',', ""))
            && !numbers.is_empty()
        {
            let is_it = field("number").eq(number);
            any = any.or(field("extra_id").is_in(numbers).and(is_it));
        }
        let days = ids(|kind| *kind == ExtraKind::Date);
        if let Ok(day) = Date::parse(word)
            && !days.is_empty()
        {
            any = any.or(field("extra_id").is_in(days).and(field("day").eq(day)));
        }
        let lower = word.to_lowercase();
        let mut options = Vec::new();
        for extra in extras {
            let named = extra.options().iter();
            let named = named.filter(|(_, name)| name.to_lowercase().contains(&lower));
            options.extend(named.map(|(id, _)| *id));
        }
        if !options.is_empty() {
            any = any.or(field("option_id").is_in(options));
        }
        if any == Domain::Nothing {
            return Ok(Domain::Nothing);
        }
        self.extra_owners(field("model").eq(model).and(any))
    }

    fn extra_owners(&mut self, values: Domain) -> Res<Domain> {
        let rows = self.sudo(|tx| {
            let found = tx.search(EXTRA_VALUE, values)?;
            tx.read(EXTRA_VALUE, &found, &["res_id"])
        })?;
        let mut ids: Vec<i64> = Vec::new();
        for value in rows.into_iter().flatten() {
            if let Value::Int(id) = value {
                ids.push(id);
            }
        }
        ids.sort_unstable();
        ids.dedup();
        Ok(match ids.is_empty() {
            true => Domain::Nothing,
            false => field("id").is_in(ids),
        })
    }

    /// A copy has what was in the first, as with the fields.
    pub(super) fn copy_extras(&mut self, model: &str, from: i64, to: i64) -> Res<()> {
        if !self.reg.takes_extras(model) {
            return Ok(());
        }
        let mut values = Vec::new();
        for extra in self.extras_of(model, Some(to))? {
            let value = self.extra_values(model, &extra, &[from])?;
            values.extend(value.into_iter().map(|value| (extra.id, value)));
        }
        values.retain(|(_, value)| *value != Value::Null);
        self.set_extras(model, to, values)
    }

    /// Takes the values with a document that is deleted.
    pub(super) fn drop_extras(&mut self, model: &ModelDef, ids: &BTreeSet<i64>) -> Res<()> {
        if !self.reg.takes_extras(&model.name) {
            return Ok(());
        }
        self.sudo(|tx| {
            for id in ids {
                let found = tx.search(EXTRA_VALUE, of_record(model, *id))?;
                if !found.is_empty() {
                    tx.delete(EXTRA_VALUE, &found)?;
                }
            }
            Ok(())
        })
    }
}
