//! The actions get a finished hash: `mui` makes it before the transaction, since that takes long.

use super::MODEL;
use crate::{SYSTEM, refuse};
use mbase::Res;
use mkernel::*;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .field(
            "has_password",
            boolean("비밀번호 있음")
                .compute(has_password, &["password"])
                .groups(&[SYSTEM]),
        )
        .action(
            Action::new("change_password", "비밀번호 바꾸기", change)
                .visible_when(field("id").eq(me()))
                .sudo()
                .read_only(),
        )
        .action(
            Action::new("reset_password", "비밀번호 새로 정하기", reset)
                .visible_when(field("id").ne(me()))
                .groups(&[SYSTEM])
                .sudo(),
        )
        .done()
}

fn has_password(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let has = !tx.text(MODEL, *id, "password")?.is_empty();
        tx.assign(MODEL, *id, "has_password", has)?;
    }
    Ok(())
}

/// The dialog has checked the present password.
fn change(tx: &mut Tx, ids: &[i64], vals: &Vals) -> Res<Outcome> {
    if ids.iter().any(|id| *id != tx.uid()) {
        return Err(refuse("자기 비밀번호만 바꿀 수 있습니다."));
    }
    store(tx, ids, vals)
}

fn reset(tx: &mut Tx, ids: &[i64], vals: &Vals) -> Res<Outcome> {
    store(tx, ids, vals)
}

fn store(tx: &mut Tx, ids: &[i64], vals: &Vals) -> Res<Outcome> {
    let hash = vals.text("password");
    if hash.is_empty() {
        return Err(refuse("새 비밀번호를 적어 주십시오."));
    }
    // One at a time, so that no two people share one.
    let [id] = ids else {
        return Err(refuse("비밀번호는 한 사람씩 정해 주십시오."));
    };
    tx.set(MODEL, *id, "password", hash)?;
    tx.post(MODEL, *id, "비밀번호를 바꾸었습니다.")?;
    Ok(Outcome::Notice("비밀번호를 바꾸었습니다.".to_string()))
}
