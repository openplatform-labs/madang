//! Some values belong to the company, and everything below it has the same ones. They are stored on each record, so
//! that lists can search them, but nobody can make them differ.

use super::MODEL;
use mbase::{Error, Res};
use mkernel::Tx;

/// For the function of a computed field that depends on the same field of `parent_id`.
pub(crate) fn follow(tx: &mut Tx, ids: &[i64], fields: &[&str]) -> Res<()> {
    for id in ids {
        if tx.link(MODEL, *id, "parent_id")?.is_none() {
            continue;
        }
        for field in fields {
            let value = tx.get(MODEL, *id, &format!("parent_id.{field}"))?;
            tx.assign(MODEL, *id, field, value)?;
        }
    }
    Ok(())
}

pub(crate) fn must_follow(tx: &mut Tx, ids: &[i64], field: &str) -> Res<()> {
    for id in ids {
        if tx.link(MODEL, *id, "parent_id")?.is_none() {
            continue;
        }
        let above = tx.get(MODEL, *id, &format!("parent_id.{field}"))?;
        if tx.get(MODEL, *id, field)? != above {
            let label = &tx.registry().field(MODEL, field)?.label;
            return Err(Error::Invalid(format!(
                "'{label}'은(는) 소속 회사에서 고쳐 주십시오."
            )));
        }
    }
    Ok(())
}
