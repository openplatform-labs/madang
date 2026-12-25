//! Who looks after a chance.

use super::MODEL;
use super::rules::title;
use crate::refuse;
use mbase::Res;
use mkernel::*;

pub(super) fn take(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let me = tx.uid();
    tx.write(MODEL, ids, vals! { "user_id" => me })?;
    told(tx, ids, "담당자가 되었습니다.")
}

/// Runs without access checks: whoever hands a chance over may not see it any more afterwards. The kernel has checked
/// that it was theirs to give.
pub(super) fn assign(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let to = args
        .link("user")
        .map_err(|_| refuse("'새 담당자'를 고르십시오."))?;
    let note = args.text("note").trim().to_string();
    tx.write(MODEL, ids, vals! { "user_id" => to })?;
    if !note.is_empty() {
        for id in ids {
            tx.post(MODEL, *id, &note)?;
        }
    }
    let name = tx.label("res.users", to)?;
    told(tx, ids, &format!("{name} 님에게 넘겼습니다."))
}

fn told(tx: &mut Tx, ids: &[i64], text: &str) -> Res<Outcome> {
    Ok(Outcome::Notice(match ids {
        [id] => format!("'{}' {text}", title(tx, *id)?),
        _ => format!("{}건: {text}", ids.len()),
    }))
}
