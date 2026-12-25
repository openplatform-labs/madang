//! Somebody must always be able to manage the users.

use super::{MODEL, SYSTEM_LOGIN};
use crate::{SYSTEM, refuse};
use mbase::Res;
use mkernel::*;
use std::collections::BTreeSet;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .constraint(&["active", "group_ids"], check_admin)
        .on_delete(keep_admin)
        .done()?;
    b.extend("res.groups")
        .constraint(&["implied_ids"], check_admin)
        .done()
}

/// The active people in a group, directly or through another group.
pub fn members(tx: &mut Tx, group: &str) -> Res<Vec<i64>> {
    tx.sudo(|tx| {
        let mut groups = BTreeSet::new();
        let mut open = tx.search("res.groups", field("code").eq(group))?;
        while let Some(group) = open.pop() {
            if groups.insert(group) {
                open.extend(tx.search("res.groups", field("implied_ids").eq(group))?);
            }
        }
        let groups: Vec<i64> = groups.into_iter().collect();
        let people = field("group_ids")
            .is_in(groups)
            .and(field("login").ne(SYSTEM_LOGIN));
        tx.search(MODEL, people)
    })
}

fn check_admin(tx: &mut Tx, _ids: &[i64]) -> Res<()> {
    if members(tx, SYSTEM)?.is_empty() {
        return Err(refuse("사용 중인 시스템 관리자가 한 명은 있어야 합니다."));
    }
    Ok(())
}

fn keep_admin(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let admins = members(tx, SYSTEM)?;
    if admins.iter().all(|admin| ids.contains(admin)) {
        return Err(refuse("사용 중인 시스템 관리자가 한 명은 있어야 합니다."));
    }
    Ok(())
}
