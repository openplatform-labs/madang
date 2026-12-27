//! What a button shows before it does anything, and whether it is still so when the user agrees.

use super::{Run, refuse};
use mbase::{Error, Res};
use mkernel::script::{Review, Shown};
use mkernel::{Access, Cmd, Tx, Vals, Value};
use mui::AskedRow;

/// The table in the dialog.
pub const TABLE: &str = "review_table";
/// The values behind the table. The program keeps them, and no browser can answer for them.
const KEPT: &str = "review_kept";

/// The name of a column.
pub fn cell(place: usize) -> String {
    format!("cell_{place}")
}

impl Run<'_> {
    /// The arguments of the dialog.
    pub fn review(&mut self, tx: &mut Tx, review: &Review) -> Res<Vals> {
        let (kept, shown) = self.look(tx, review, true)?;
        let mut args = Vals::new();
        args.put(KEPT, kept);
        args.put(TABLE, shown);
        Ok(args)
    }

    /// Refuses if the user has seen nothing, or something else than what is there now.
    pub fn compare(&mut self, tx: &mut Tx, review: &Review) -> Res<()> {
        if !self.args.has(KEPT) {
            return Err(refuse("먼저 내용을 확인하십시오."));
        }
        let (kept, _) = self.look(tx, review, false)?;
        let mut now = Vals::new();
        now.put(KEPT, kept);
        if self.args.get(KEPT) != now.get(KEPT) {
            return Err(refuse("내용이 바뀌었습니다. 다시 확인하십시오."));
        }
        for ask in &review.asks {
            let answer = self.args.value(&ask.name);
            if ask.is_required && answer.is_empty() {
                return Err(refuse(&format!("'{}'을(를) 적으십시오.", ask.label)));
            }
            if !ask.model.is_empty()
                && let Some(id) = answer.as_ref_id()
                && !tx.may_record(&ask.model, id, Access::Read)?
            {
                return Err(Error::Access(format!(
                    "'{}'을(를) 볼 권한이 없습니다.",
                    ask.label
                )));
            }
        }
        Ok(())
    }

    /// The values, and the same as text for people if it is wanted.
    fn look(&mut self, tx: &mut Tx, review: &Review, shows: bool) -> Res<(Vec<Cmd>, Vec<Cmd>)> {
        let (mut kept, mut shown) = (Vec::new(), Vec::new());
        for rows in &review.rows {
            let records = match &rows.each {
                Some((name, list)) => {
                    let records = self.records(tx, list)?.into_iter();
                    records
                        .map(|id| Some((name.clone(), Value::Ref(id))))
                        .collect()
                }
                None => vec![None],
            };
            for record in records {
                let known = self.names.len();
                self.names.extend(record);
                let (mut values, mut texts) = (Vals::new(), Vals::new());
                for (place, parts) in rows.cells.iter().enumerate() {
                    let mut text: Vec<String> = Vec::new();
                    for (part, what) in parts.iter().enumerate() {
                        let value = self.value(tx, &what.value)?;
                        if shows {
                            text.push(show(tx, what, &value)?);
                        }
                        values.put(&format!("{place}.{part}"), value);
                    }
                    texts.put(&cell(place), text.join(" "));
                }
                self.names.truncate(known);
                kept.push(Cmd::Create(values));
                let no = i64::try_from(kept.len()).unwrap_or(i64::MAX);
                shown.push(AskedRow::new(no, texts).cmd());
            }
        }
        // Another record can have the same values, and another button can show the same. Neither has been agreed to.
        let mut watched = Vals::new();
        watched.put("button", Value::Text(review.name.clone()));
        if let Some((_, this)) = self.names.first() {
            watched.put("record", this.clone());
        }
        for (place, watch) in review.watch.iter().enumerate() {
            let value = self.value(tx, watch)?;
            watched.put(&place.to_string(), value);
        }
        kept.push(Cmd::Create(watched));
        Ok((kept, shown))
    }
}

fn show(tx: &mut Tx, what: &Shown, value: &Value) -> Res<String> {
    Ok(match value {
        Value::Ref(id) => tx.name_of(&what.model, *id)?,
        Value::Text(text) => {
            let option = what.options.iter().find(|(key, _)| key == text);
            option.map_or_else(|| text.clone(), |(_, label)| label.clone())
        }
        Value::Bool(true) => "예".to_string(),
        Value::Bool(false) => "아니오".to_string(),
        Value::Int(number) => number.to_string(),
        Value::Dec(number) => number.shown(),
        Value::Date(date) => date.to_string(),
        _ => String::new(),
    })
}
