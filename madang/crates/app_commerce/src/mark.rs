//! What customers call a record instead of its number, which would tell them how many there are and let them try the next
//! one. A record gets its mark when it is told to a customer for the first time, so nothing changes for what never is.

use mbase::Res;
use mbase::crypto::{random_bytes, to_hex};
use mkernel::*;
use std::collections::BTreeMap;

pub const MODEL: &str = "commerce.mark";
const BYTES: usize = 16;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    // No rule opens it to anybody.
    b.model(MODEL, "밖에서 부르는 표")
        .field("model", text("모델").required())
        .field("res_id", integer("번호").required().indexed())
        .field("mark", text("표").required().indexed())
        .title("mark")
        .unique(&["model", "res_id"], "이미 표가 있습니다.")
        .unique(&["mark"], "이미 있는 표입니다.")
        .done()
}

/// The marks of these records, new ones for those that have none.
pub fn of_all(tx: &mut Tx, model: &str, ids: &[i64]) -> Res<BTreeMap<i64, String>> {
    tx.sudo(|tx| {
        let known = field("model")
            .eq(model)
            .and(field("res_id").is_in(ids.to_vec()));
        let mut marks = BTreeMap::new();
        for id in tx.search(MODEL, known)? {
            marks.insert(tx.int(MODEL, id, "res_id")?, tx.text(MODEL, id, "mark")?);
        }
        for id in ids {
            if !marks.contains_key(id) {
                let mark = to_hex(&random_bytes(BYTES)?);
                let vals = vals! { "model" => model, "res_id" => *id, "mark" => &mark };
                tx.create(MODEL, vals)?;
                marks.insert(*id, mark);
            }
        }
        Ok(marks)
    })
}

pub fn of(tx: &mut Tx, model: &str, id: i64) -> Res<String> {
    let marks = of_all(tx, model, &[id])?;
    Ok(marks.into_values().next().unwrap_or_default())
}

/// The record with this mark if it is one of `mine`. Whoever asks can't tell another's from one that isn't there.
pub fn find(tx: &mut Tx, model: &str, mark: &str, mine: &Domain) -> Res<Option<i64>> {
    if mark.is_empty() {
        return Ok(None);
    }
    tx.sudo(|tx| {
        let known = field("mark").eq(mark).and(field("model").eq(model));
        let Some(known) = tx.find(MODEL, known)? else {
            return Ok(None);
        };
        let id = tx.int(MODEL, known, "res_id")?;
        tx.find(model, field("id").eq(id).and(mine.clone()))
    })
}
