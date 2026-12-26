//! Which group of the directory gives which group here.

use super::{MODEL, RIGHT};
use crate::refuse;
use app_base::{SYSTEM, USER, user};
use mbase::Res;
use mkernel::*;
use std::collections::BTreeSet;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.model(RIGHT, "권한 대응")
        .field(
            "directory_id",
            many2one("연결", MODEL).required().on_delete_cascade(),
        )
        .field("name", text("AD 그룹의 이름").required())
        .field("key", text("AD 그룹의 ID").required())
        .field(
            "group_id",
            many2one("마당 그룹", "res.groups")
                .required()
                .on_delete_cascade()
                .limit_to(field("code").ne(SYSTEM).and(field("code").ne(USER))),
        )
        .unique(
            &["directory_id", "key", "group_id"],
            "같은 대응이 이미 있습니다.",
        )
        .constraint(&["group_id"], check)
        .permit(SYSTEM, "crud", Domain::All)
        .done()?;
    // Also when somebody puts the administrators into a group that is mapped already.
    b.extend("res.groups")
        .constraint(&["implied_ids"], check)
        .done()?;
    b.extend(user::MODEL)
        .field(
            "directory_group_ids",
            many2many("AD에서 온 그룹", "res.groups")
                .readonly()
                .no_copy()
                .groups(&[SYSTEM])
                .help("동기화가 준 그룹입니다. 동기화는 이것만 거둡니다."),
        )
        .field(
            "closed_by_sync",
            boolean("돌아오면 동기화가 다시 엶")
                .no_copy()
                .groups(&[SYSTEM])
                .tracked()
                .help("동기화가 막은 계정입니다. 끄면 AD에서 돌아와도 막힌 채로 둡니다."),
        )
        .on_change(&["active"], forget_closing)
        .done()
}

/// Whoever could change such a group in the directory would be an administrator here.
fn check(tx: &mut Tx, _: &[i64]) -> Res<()> {
    let mapped: Vec<i64> = {
        let rights = tx.search(RIGHT, Domain::All)?;
        let mut groups = Vec::new();
        for right in rights {
            groups.extend(tx.link(RIGHT, right, "group_id")?);
        }
        groups
    };
    let system = tx.xid(&format!("group/{SYSTEM}"))?;
    for group in mapped {
        if implied(tx, group)?.contains(&system) {
            return Err(refuse(
                "'마당 그룹'에는 시스템 관리자를 품은 그룹을 쓸 수 없습니다. AD 그룹을 고치는 사람이 누구나 관리자가 됩니다.",
            ));
        }
    }
    Ok(())
}

fn implied(tx: &mut Tx, group: i64) -> Res<BTreeSet<i64>> {
    let mut found = BTreeSet::new();
    let mut open = vec![group];
    while let Some(group) = open.pop() {
        if found.insert(group) {
            open.extend(tx.links("res.groups", group, "implied_ids")?);
        }
    }
    Ok(found)
}

/// An account in use is closed by nobody.
fn forget_closing(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.flag(user::MODEL, *id, "active")? && tx.flag(user::MODEL, *id, "closed_by_sync")? {
            tx.set(user::MODEL, *id, "closed_by_sync", false)?;
        }
    }
    Ok(())
}
