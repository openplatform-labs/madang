//! The segment of a project. All that is for the project goes there, whoever sells or buys it.

use crate::axis::{OF, SALE_LINE, has_started};
use crate::find::{self, Found};
use crate::segment;
use app_account::entry::LINE;
use app_job::job::MODEL;
use app_purchase::line as purchase;
use app_stock::moves;
use mbase::Res;
use mkernel::*;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .field(
            OF,
            many2one("부문", segment::MODEL)
                .on_delete_restrict()
                .check_company()
                .limit_to(field("is_leaf").eq(true))
                .tracked()
                .help("이 프로젝트의 매출과 원가가 모두 이 부문으로 갑니다. 바꾸면 아직 입출고나 전기를 하지 않은 품목만 따라갑니다."),
        )
        .on_create(added)
        .on_change(&[OF], changed)
        .done()
}

fn added(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if let Some(own) = tx.link(MODEL, *id, OF)?
            && !tx.flag(segment::MODEL, own, "active")?
        {
            return Err(crate::refuse("보관한 부문은 새로 고를 수 없습니다."));
        }
    }
    Ok(())
}

/// What has begun stays with the old one until its end, so that no order is half here and half there.
fn changed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    added(tx, ids)?;
    for id in ids {
        let own = field(&format!("{}.job_id", app_job::OF)).eq(*id);
        for model in [SALE_LINE, purchase::MODEL] {
            for line in tx.search(model, own.clone())? {
                if !has_started(tx, model, line)? {
                    let found = find::of_order_line(tx, model, line)?;
                    follow(tx, model, line, found)?;
                }
            }
        }
        let open = own.clone().and(field("state").ne("done"));
        for line in tx.search(moves::MODEL, open)? {
            let found = find::of_move(tx, line)?;
            follow(tx, moves::MODEL, line, found)?;
        }
        for line in tx.search(LINE, own.and(field("state").ne("posted")))? {
            let found = find::of_line(tx, line)?;
            follow(tx, LINE, line, found)?;
        }
    }
    Ok(())
}

fn follow(tx: &mut Tx, model: &str, id: i64, found: Found) -> Res<()> {
    if tx.link(model, id, OF)? != found.segment() {
        tx.set(model, id, OF, found.segment())?;
    }
    Ok(())
}
