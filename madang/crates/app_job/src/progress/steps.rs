//! The steps of an element that is measured by them, each with its share.

use super::STEP;
use crate::{MANAGER, OWNER, USER, element, job, refuse};
use mbase::{Dec, Error, Res};
use mkernel::*;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.model(STEP, "진척 단계")
        .field(
            "element_id",
            many2one("작업", element::MODEL)
                .required()
                .on_delete_cascade(),
        )
        .field("name", text("단계").required())
        .field(
            "share",
            decimal("몫(%)").digits(2).required().help(
                "이 단계가 끝나면 진척이 얼마나 느는지입니다. 모두 더해 100이 되어야 합니다.",
            ),
        )
        .field("sequence", integer("순서").default(10))
        .field(
            "company_id",
            related("회사", "element_id.company_id").stored(),
        )
        .order("element_id, sequence, id")
        .private_names()
        .constraint(&["share"], check)
        .permit(USER, "r", field("element_id").allows(Access::Read))
        .permit(OWNER, "crud", job::led_by_me("element_id.job_id.user_id"))
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies())
        .done()
}

fn check(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let share = tx.dec(STEP, *id, "share")?;
        if !share.is_positive() || share > Dec::from(100) {
            return Err(refuse("단계의 몫은 0보다 크고 100 이하입니다."));
        }
    }
    Ok(())
}

/// All steps of an element with their shares, which have to make a whole.
pub(super) fn of(tx: &mut Tx, element: i64) -> Res<Vec<(i64, String, Dec)>> {
    let own = Query::new(field("element_id").eq(element)).order("sequence, id");
    let mut found = Vec::new();
    let mut sum = Dec::ZERO;
    for id in tx.page(STEP, &own)? {
        let share = tx.dec(STEP, id, "share")?;
        sum = sum.add(share)?;
        found.push((id, tx.text(STEP, id, "name")?, share));
    }
    if sum != Dec::from(100) {
        return Err(Error::Invalid(format!(
            "단계의 몫을 모두 더하면 100이어야 합니다. 지금은 {}입니다. 작업을 열어 단계를 고치십시오.",
            sum.shown()
        )));
    }
    Ok(found)
}
