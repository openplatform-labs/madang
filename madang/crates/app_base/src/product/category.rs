use super::CATEGORY;
use crate::{PRODUCT_MANAGER, SYSTEM, USER};
use mbase::Res;
use mkernel::*;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.model(CATEGORY, "상품 분류")
        .field("name", text("이름").required())
        .field(
            "parent_id",
            many2one("상위 분류", CATEGORY).on_delete_restrict(),
        )
        .field("child_ids", one2many("하위 분류", CATEGORY, "parent_id"))
        .field(
            "full_name",
            text("전체 이름")
                .compute(full_name, &["name", "parent_id", "parent_id.full_name"])
                .stored()
                .recursive(),
        )
        .parent("parent_id")
        .title("full_name")
        .order("full_name")
        .search_by(&["full_name"])
        .unique(
            &["parent_id", "name"],
            "'이름'이 같은 분류가 같은 자리에 이미 있습니다.",
        )
        .permit(USER, "r", Domain::All)
        .permit(PRODUCT_MANAGER, "crud", Domain::All)
        .permit(SYSTEM, "crud", Domain::All)
        .done()
}

/// The category itself, then its parent, and so on up to the top.
pub fn path(tx: &mut Tx, category: i64) -> Res<Vec<i64>> {
    tx.sudo(|tx| {
        let mut path = vec![category];
        let mut here = category;
        while let Some(above) = tx.link(CATEGORY, here, "parent_id")? {
            path.push(above);
            here = above;
        }
        Ok(path)
    })
}

fn full_name(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut name = tx.text(CATEGORY, *id, "name")?;
        if tx.link(CATEGORY, *id, "parent_id")?.is_some() {
            let above = tx.text(CATEGORY, *id, "parent_id.full_name")?;
            name = format!("{above} / {name}");
        }
        tx.assign(CATEGORY, *id, "full_name", name)?;
    }
    Ok(())
}
