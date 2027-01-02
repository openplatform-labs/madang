//! Who answers for a segment sees its result and the lines behind it, and those of all segments below it. Of the others
//! they hear the names and no amounts. The rule is on the lines of the ledger, so that every sum of them keeps to it.

use crate::axis::OF;
use crate::find::RESULT;
use crate::segment;
use app_account::account;
use app_account::entry::LINE;
use app_base::{COST, user};
use mbase::Res;
use mkernel::*;
use std::collections::BTreeSet;

/// Sees the result of the segments that they are in charge of.
pub const OWNER: &str = "segment.owner";

/// Whoever is in charge of the segment or of one above it.
pub(crate) const OWNERS: &str = "owner_ids";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    // The result has the cost of what was sold in it.
    b.group(OWNER, "부문 책임", &[COST]);
    b.extend(segment::MODEL)
        .field(
            OWNERS,
            many2many("손익을 보는 책임자", "res.users")
                .compute(owners, &["user_id", "parent_id", "parent_id.owner_ids"])
                .stored()
                .recursive(),
        )
        .done()?;
    // The names of the accounts are the rows of the report.
    b.extend(account::MODEL)
        .permit(OWNER, "r", Domain::All)
        .done()?;
    b.extend(LINE).permit(OWNER, "r", led()).done()?;
    b.seed(seed);
    Ok(())
}

/// Only what is in the result by now. A draft may still go elsewhere, and the other lines of an entry are of no segment.
fn led() -> Domain {
    field(OF)
        .any(field(OWNERS).eq(me()))
        .and(field("state").eq("posted"))
        .and(field("account_type").is_in(RESULT))
        .and(in_my_companies())
}

fn owners(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut found = BTreeSet::new();
        found.extend(tx.link(segment::MODEL, *id, "user_id")?);
        if tx.link(segment::MODEL, *id, "parent_id")?.is_some() {
            found.extend(tx.links(segment::MODEL, *id, "parent_id.owner_ids")?);
        }
        let found: Vec<i64> = found.into_iter().collect();
        tx.assign(segment::MODEL, *id, OWNERS, found)?;
    }
    Ok(())
}

fn seed(tx: &mut Tx) -> Res<()> {
    user::explain_groups(
        tx,
        &[(
            OWNER,
            "책임자인 부문과 그 아래 부문의 손익계산서와 그 거래를 봅니다. 다른 부문과 회사의 금액은 보이지 않습니다. 한 사람의 급여를 한 줄로 적으면 그 금액도 보입니다.",
        )],
    )
}
