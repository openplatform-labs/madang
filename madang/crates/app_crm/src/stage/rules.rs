//! What keeps the board in order when a manager changes the stages.

use super::{LAST, MODEL};
use crate::{lead, refuse};
use mbase::{Error, Res};
use mkernel::*;

pub(super) fn check_numbers(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !(0..=100).contains(&tx.int(MODEL, *id, "probability")?) {
            return Err(refuse("'성공 확률(%)'은 0부터 100까지입니다."));
        }
        let is_open = tx.text(MODEL, *id, "result")? == "open";
        if is_open && !(0..=LAST).contains(&tx.int(MODEL, *id, "sequence")?) {
            return Err(Error::Invalid(format!("'순서'는 0부터 {LAST}까지입니다.")));
        }
    }
    Ok(())
}

/// A chance without a team, or of a new team, needs a stage as well.
pub(super) fn keep_one(tx: &mut Tx, _ids: &[i64]) -> Res<()> {
    must_stay(tx, &[])
}

fn must_stay(tx: &mut Tx, gone: &[i64]) -> Res<()> {
    let shared = field("team_ids").is_empty().and(field("result").eq("open"));
    if tx.count(MODEL, shared.and(field("id").not_in(gone)))? == 0 {
        return Err(refuse("모든 팀이 쓰는 단계가 적어도 하나 있어야 합니다."));
    }
    Ok(())
}

/// The chances in an archived stage would stand in a column that nobody can drop them on.
pub(super) fn keep_used(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let used = field("stage_id").eq(*id).and(field("state").eq("open"));
        if !tx.flag(MODEL, *id, "active")? && tx.count(lead::MODEL, used)? > 0 {
            let name = tx.text(MODEL, *id, "name")?;
            return Err(Error::Invalid(format!(
                "'{name}' 단계에 진행 중인 기회가 있습니다. 다른 단계로 옮긴 뒤에 보관하십시오."
            )));
        }
    }
    Ok(())
}

pub(super) fn before_delete(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    must_stay(tx, ids)
}
