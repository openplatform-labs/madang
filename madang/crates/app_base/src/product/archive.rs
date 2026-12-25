//! A template is in use exactly as long as one of its products is.

use super::variants::sync;
use super::{MODEL, TEMPLATE};
use crate::refuse;
use mbase::Res;
use mkernel::*;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .on_change(&["active"], follow_product)
        .done()?;
    b.extend(TEMPLATE)
        .on_change(&["active"], follow_template)
        .constraint(&["active", "variant_ids.active"], check_in_use)
        .done()
}

fn products_in_use(tx: &mut Tx, template: i64) -> Res<Vec<i64>> {
    let own = field("template_id").eq(template);
    tx.search(MODEL, own.and(field("active").eq(true)))
}

fn follow_product(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let Some(template) = tx.link(MODEL, *id, "template_id")? else {
            continue;
        };
        let in_use = !products_in_use(tx, template)?.is_empty();
        if tx.flag(TEMPLATE, template, "active")? != in_use {
            tx.set(TEMPLATE, template, "active", in_use)?;
        }
    }
    Ok(())
}

/// A template that comes back without any product brings back all of them.
fn follow_template(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let in_use = products_in_use(tx, *id)?;
        if !tx.flag(TEMPLATE, *id, "active")? {
            if !in_use.is_empty() {
                tx.write(MODEL, &in_use, vals! { "active" => false })?;
            }
        } else if in_use.is_empty() {
            sync(tx, *id)?;
        }
    }
    Ok(())
}

fn check_in_use(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let in_use = !products_in_use(tx, *id)?.is_empty();
        if tx.flag(TEMPLATE, *id, "active")? != in_use {
            return Err(refuse(
                "사용 중인 상품이 하나도 없으면 공통 정보도 보관해야 합니다.",
            ));
        }
    }
    Ok(())
}
