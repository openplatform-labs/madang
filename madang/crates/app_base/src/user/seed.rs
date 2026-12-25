use super::{MODEL, explain_groups};
use crate::{COST, PARTNER_MANAGER, PRODUCT_MANAGER, SYSTEM, USER};
use mbase::Res;
use mkernel::*;

/// The first administrator. Nobody can log in as such until the program has set a password.
pub(super) fn seed(tx: &mut Tx) -> Res<()> {
    let company = tx.xid("base.company")?;
    let mut groups = Vec::new();
    for group in [SYSTEM, PARTNER_MANAGER, PRODUCT_MANAGER] {
        groups.push(tx.xid(&format!("group/{group}"))?);
    }
    tx.seed(
        "base.admin",
        MODEL,
        vals! {
            "name" => "관리자",
            "login" => "admin",
            "company_id" => company,
            "company_ids" => vec![company],
            "group_ids" => groups,
        },
    )?;
    explain_groups(
        tx,
        &[
            (
                USER,
                "로그인해서 거래처와 상품을 봅니다. 모든 사람이 여기에 듭니다.",
            ),
            (PARTNER_MANAGER, "거래처, 담당자, 태그를 적고 고칩니다."),
            (COST, "상품의 원가와 공급처 가격을 봅니다."),
            (
                PRODUCT_MANAGER,
                "상품, 분류, 가격표, 공급처 가격을 적고 고칩니다.",
            ),
            (SYSTEM, "회사, 사용자, 권한, 번호 규칙을 정합니다."),
        ],
    )
}

/// Puts the first administrator into the groups of a module. It belongs into a function for `tx.seed_once`, so that a
/// group that was taken away later stays away.
pub fn give_admin(tx: &mut Tx, groups: &[&str]) -> Res<()> {
    let admin = tx.xid("base.admin")?;
    add_groups(tx, admin, groups)
}

/// The groups that the user has already stay.
pub fn add_groups(tx: &mut Tx, user: i64, groups: &[&str]) -> Res<()> {
    let mut added = Vec::new();
    for group in groups {
        added.push(Cmd::Link(tx.xid(&format!("group/{group}"))?));
    }
    tx.set(MODEL, user, "group_ids", added)
}
