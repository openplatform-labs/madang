//! The next action: finishing one and setting the following one is one step for the user.

use super::MODEL;
use super::rules::one;
use crate::refuse;
use mbase::Res;
use mkernel::*;

pub(super) fn finish(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let id = one(ids)?;
    let done = args.text("done").trim().to_string();
    if done.is_empty() {
        return Err(refuse("'한 일'을 적으십시오."));
    }
    let memo = args.text("memo").trim().to_string();
    let entry = if memo.is_empty() {
        format!("완료: {done}")
    } else {
        format!("완료: {done}\n{memo}")
    };
    tx.post(MODEL, id, &entry)?;
    set(tx, id, args)?;
    let next = tx.text(MODEL, id, "next_text")?;
    Ok(Outcome::Notice(if next.is_empty() {
        format!("'{done}' 마쳤습니다. 다음 행동은 정하지 않았습니다.")
    } else {
        format!("'{done}' 마쳤습니다. 다음은 {next}입니다.")
    }))
}

pub(super) fn plan(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let id = one(ids)?;
    set(tx, id, args)?;
    let next = tx.text(MODEL, id, "next_text")?;
    if next.is_empty() {
        return Err(refuse("'다음 행동'을 적으십시오."));
    }
    Ok(Outcome::Notice(format!("다음은 {next}입니다.")))
}

fn set(tx: &mut Tx, id: i64, args: &Vals) -> Res<()> {
    let date = args.value("next_date");
    if let Value::Date(date) = date
        && date < tx.today()
    {
        return Err(refuse("'할 날'은 오늘이나 그 뒤로 고르십시오."));
    }
    let vals = vals! {
        "next_action" => args.text("next_action").trim(),
        "next_date" => date,
    };
    tx.write(MODEL, &[id], vals)
}

/// What was planned is most often what has been done.
pub(super) fn planned(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    Ok(match ids {
        [id] => vals! { "done" => tx.text(MODEL, *id, "next_action")? },
        _ => Vals::new(),
    })
}
