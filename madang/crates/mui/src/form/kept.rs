//! What the browser keeps for a form that isn't saved yet, at `paths::form_state`. It comes back with every request, so
//! a form survives a new login and a restart, and two tabs don't disturb each other. A seal shows that it is ours:
//! handlers may have written what the user could not have, so nobody may write into it.

use super::wire::{self, malformed};
use crate::paths;
use crate::place::FormPlace;
use mbase::crypto::{from_hex, hmac_sha256, random_bytes, same_bytes, sha256, to_hex};
use mbase::{Error, Json, Res};
use mkernel::{Tx, Vals, Value};

/// The key of the seals, in the settings of the installation.
const KEY: &str = "mui.form_key";
const KEY_BYTES: usize = 32;
/// What stands for the text of a file.
const SUM: &str = "sha256";
const EDITED: &str = "edited";

#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    /// Tells this form from others, so that it isn't saved twice.
    pub name: String,
    pub model: String,
    pub id: Option<i64>,
    /// `Draft::edits` of the last answer.
    pub edits: Vals,
    /// The `write_seq` of the record when the form was opened. 0 for a new one.
    pub seen: i64,
    /// What the last answer has put at `/draft`. What differs now is what the user has done.
    pub shown: Json,
    /// The inputs that were hidden or read-only.
    pub closed: Vec<String>,
    pub tables: Vec<KeptTable>,
    /// The digest of the components of the last answer.
    pub look: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeptTable {
    pub field: String,
    /// The lines that aren't saved, in the order in which the kernel counts them.
    pub made: Vec<Made>,
    /// The lines by their id in the browser, with the number that sorts them.
    pub order: Vec<(String, i64)>,
    /// The cells of a line that the user adds.
    pub blank: Json,
}

/// A line that isn't saved yet.
#[derive(Debug, Clone, PartialEq)]
pub struct Made {
    /// Its id in the browser.
    pub id: String,
    /// Whether anybody has put something into it.
    pub is_touched: bool,
}

impl Kept {
    pub fn new(model: &str, id: Option<i64>, seen: i64) -> Res<Kept> {
        Ok(Kept {
            name: to_hex(&random_bytes(12)?),
            model: model.to_string(),
            id,
            edits: Vals::new(),
            seen,
            shown: Json::Obj(Vec::new()),
            closed: Vec::new(),
            tables: Vec::new(),
            look: String::new(),
        })
    }

    /// The table with this name, made if needed.
    pub fn table(&mut self, field: &str) -> Res<&mut KeptTable> {
        if !self.tables.iter().any(|table| table.field == field) {
            self.tables.push(KeptTable {
                field: field.to_string(),
                made: Vec::new(),
                order: Vec::new(),
                blank: Json::Obj(Vec::new()),
            });
        }
        let found = self.tables.iter_mut().find(|table| table.field == field);
        found.ok_or_else(|| Error::Bug(format!("{field} 표를 잃었습니다.")))
    }

    pub fn known_table(&self, field: &str) -> Option<&KeptTable> {
        self.tables.iter().find(|table| table.field == field)
    }

    pub fn is_closed(&self, path: &str) -> bool {
        self.closed.iter().any(|closed| closed == path)
    }

    /// The text of a file can be nearly as large as a request, so the state has only its sum. The text itself comes back
    /// from the input. `files` are the paths of such inputs.
    pub fn without_files(&self, files: &[String]) -> Kept {
        let mut kept = self.clone();
        let Json::Obj(shown) = &mut kept.shown else {
            return kept;
        };
        for (path, value) in shown {
            if !files.contains(path) || self.is_closed(path) {
                continue;
            }
            if let Json::Str(text) = value {
                let was_edited = kept.edits.take(path).is_some();
                *value = Json::obj(vec![
                    (SUM, Json::from(to_hex(&sha256(text.as_bytes())))),
                    (EDITED, Json::Bool(was_edited)),
                ]);
            }
        }
        kept
    }

    /// Undoes `without_files` where `sent`, what the browser has at `/draft`, still is the same text. Any other is a change.
    pub fn take_files(&mut self, sent: &Json) {
        let Json::Obj(shown) = &mut self.shown else {
            return;
        };
        for (path, value) in shown {
            let (Ok(sum), Some(Json::Str(text))) = (value.str(SUM), sent.get(path)) else {
                continue;
            };
            if to_hex(&sha256(text.as_bytes())) != sum {
                continue;
            }
            if value.bool(EDITED).unwrap_or(false) {
                self.edits.put(path, Value::Text(text.clone()));
            }
            *value = Json::from(text.as_str());
        }
    }

    pub fn sealed(&self, tx: &mut Tx) -> Res<Json> {
        let state = self.json().to_string();
        let seal = seal(tx, &state)?;
        Ok(Json::obj(vec![
            ("state", Json::from(state)),
            ("seal", Json::from(to_hex(&seal))),
        ]))
    }

    /// The state of the form at this place.
    pub fn of_place(tx: &mut Tx, main: &Json, place: &FormPlace) -> Res<Kept> {
        let kept = Kept::read(tx, main)?;
        if kept.model != place.model || kept.id != place.id {
            return Err(malformed());
        }
        Ok(kept)
    }

    /// From the data model of `main`, which can be anything.
    pub fn read(tx: &mut Tx, main: &Json) -> Res<Kept> {
        let sent = main
            .path(paths::form_state().path())
            .ok_or_else(malformed)?;
        let state = sent.str("state")?;
        let given = from_hex(sent.str("seal")?).map_err(|_| malformed())?;
        if !same_bytes(&given, &seal(tx, state)?) {
            return Err(malformed());
        }
        Kept::from_json(&Json::parse(state)?)
    }

    fn json(&self) -> Json {
        let closed = self.closed.iter().map(|path| Json::from(path.as_str()));
        let tables = self.tables.iter().map(|table| table.json());
        Json::obj(vec![
            ("name", Json::from(self.name.as_str())),
            ("model", Json::from(self.model.as_str())),
            ("id", self.id.map_or(Json::Null, Json::from)),
            ("edits", wire::write(&self.edits)),
            ("seen", Json::from(self.seen)),
            ("shown", self.shown.clone()),
            ("closed", Json::Arr(closed.collect())),
            ("tables", Json::Arr(tables.collect())),
            ("look", Json::from(self.look.as_str())),
        ])
    }

    fn from_json(json: &Json) -> Res<Kept> {
        let mut closed = Vec::new();
        for path in json.arr("closed")? {
            closed.push(path.as_str().ok_or_else(malformed)?.to_string());
        }
        let mut tables = Vec::new();
        for table in json.arr("tables")? {
            tables.push(KeptTable::from_json(table)?);
        }
        Ok(Kept {
            name: json.str("name")?.to_string(),
            model: json.str("model")?.to_string(),
            id: json.get("id").and_then(|id| id.as_int()),
            edits: wire::read(json.get("edits").ok_or_else(malformed)?)?,
            seen: json.int("seen")?,
            shown: json.get("shown").cloned().ok_or_else(malformed)?,
            closed,
            tables,
            look: json.str("look")?.to_string(),
        })
    }
}

impl KeptTable {
    /// The number of a line for the kernel: its id, or a negative one if it isn't saved.
    pub fn number(&self, row: &str) -> Option<i64> {
        match self.made.iter().position(|made| made.id == row) {
            Some(place) => i64::try_from(place).ok()?.checked_add(1)?.checked_neg(),
            None => row.parse().ok(),
        }
    }

    /// The id of a line in the browser. The opposite of `number`.
    pub fn row(&self, number: i64) -> String {
        let place = number.checked_neg().and_then(|place| place.checked_sub(1));
        let place = place.and_then(|place| usize::try_from(place).ok());
        match place.and_then(|place| self.made.get(place)) {
            Some(made) => made.id.clone(),
            None => number.to_string(),
        }
    }

    pub fn touch(&mut self, row: &str) {
        for made in self.made.iter_mut().filter(|made| made.id == row) {
            made.is_touched = true;
        }
    }

    /// Gives ids to the lines that handlers have made, so that there are `count`.
    pub fn count_in(&mut self, count: usize) {
        while self.made.len() < count {
            let mut id = format!("new_made_{}", self.made.len());
            while self.made.iter().any(|made| made.id == id) {
                id.push('_');
            }
            self.made.push(Made {
                id,
                is_touched: true,
            });
        }
    }

    fn json(&self) -> Json {
        let made = self.made.iter().map(|made| {
            let id = Json::from(made.id.as_str());
            Json::Arr(vec![id, Json::Bool(made.is_touched)])
        });
        let order = self.order.iter().map(|(id, number)| {
            let id = Json::from(id.as_str());
            Json::Arr(vec![id, Json::from(*number)])
        });
        Json::obj(vec![
            ("field", Json::from(self.field.as_str())),
            ("made", Json::Arr(made.collect())),
            ("order", Json::Arr(order.collect())),
            ("blank", self.blank.clone()),
        ])
    }

    fn from_json(json: &Json) -> Res<KeptTable> {
        let mut table = KeptTable {
            field: json.str("field")?.to_string(),
            made: Vec::new(),
            order: Vec::new(),
            blank: json.get("blank").cloned().ok_or_else(malformed)?,
        };
        for made in json.arr("made")? {
            let Some([Json::Str(id), Json::Bool(is_touched)]) = made.as_arr() else {
                return Err(malformed());
            };
            table.made.push(Made {
                id: id.clone(),
                is_touched: *is_touched,
            });
        }
        for line in json.arr("order")? {
            let Some([Json::Str(id), Json::Int(number)]) = line.as_arr() else {
                return Err(malformed());
            };
            table.order.push((id.clone(), *number));
        }
        Ok(table)
    }
}

/// Over the state and the user, so that nobody saves a form that somebody else has filled in.
fn seal(tx: &mut Tx, state: &str) -> Res<[u8; 32]> {
    let key = match tx.setting(KEY)? {
        Some(key) => from_hex(&key)?,
        None => {
            let key = random_bytes(KEY_BYTES)?;
            tx.set_setting(KEY, &to_hex(&key))?;
            key
        }
    };
    let message = format!("{}\n{state}", tx.uid());
    Ok(hmac_sha256(&key, message.as_bytes()))
}
