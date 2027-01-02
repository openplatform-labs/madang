//! The segments of a company, one below the other. Documents only stand on those that have none below.

use crate::axis::{LINES, OF};
use crate::{first, refuse, settings};
use app_account::{MANAGER, settings::MODEL as SETTINGS};
use app_base::{USER, company};
use app_job::job;
use mbase::{Error, Res};
use mkernel::*;

pub const MODEL: &str = "segment.segment";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "부문")
        .field("name", text("이름").required().tracked())
        .field(
            "parent_id",
            many2one("위 부문", MODEL)
                .limit_to(field("active").eq(true))
                .check_company()
                .on_delete_restrict()
                .tracked(),
        )
        .field("child_ids", one2many("아래 부문", MODEL, "parent_id"))
        .field(
            "full_name",
            text("전체 이름")
                .compute(full_name, &["name", "parent_id", "parent_id.full_name"])
                .stored()
                .recursive(),
        )
        .field(
            "is_leaf",
            boolean("맨 아래 부문")
                .compute(is_leaf, &["child_ids"])
                .stored(),
        )
        .field(
            "user_id",
            many2one("책임자", "res.users")
                .on_delete_restrict()
                .tracked()
                .help("'부문 책임' 권한이 있는 사람이면 이 부문과 그 아래 부문의 손익을 봅니다."),
        )
        .field(
            "company_id",
            many2one("회사", company::MODEL)
                .required()
                .on_delete_restrict()
                .default(my_company()),
        )
        .field("active", boolean("사용").default(true).tracked())
        .parent("parent_id")
        .title("full_name")
        .order("full_name, id")
        .search_by(&["full_name"])
        .unique(
            &["company_id", "name"],
            "'이름'이 같은 부문이 이미 있습니다. 보관한 부문도 확인해 주십시오.",
        )
        .constraint(&["parent_id"], check_parent)
        .constraint(&["active", "parent_id.active"], check_active)
        .on_change(&["company_id"], keep_company)
        .logged()
        .permit(USER, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies())
        .done()?;
    b.extend(company::MODEL)
        .field("segment_ids", one2many("부문", MODEL, "company_id"))
        .field(
            "has_segments",
            boolean("부문을 씀")
                .compute(has_segments, &["segment_ids"])
                .stored(),
        )
        .done()
}

/// Those that a new document may stand on.
pub(crate) fn usable() -> Domain {
    field("is_leaf").eq(true).and(field("active").eq(true))
}

fn has_segments(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let has = !tx.links(company::MODEL, *id, "segment_ids")?.is_empty();
        tx.assign(company::MODEL, *id, "has_segments", has)?;
    }
    Ok(())
}

fn full_name(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut name = tx.text(MODEL, *id, "name")?;
        if tx.link(MODEL, *id, "parent_id")?.is_some() {
            let above = tx.text(MODEL, *id, "parent_id.full_name")?;
            name = format!("{above} / {name}");
        }
        tx.assign(MODEL, *id, "full_name", name)?;
    }
    Ok(())
}

fn is_leaf(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_leaf = tx.links(MODEL, *id, "child_ids")?.is_empty();
        tx.assign(MODEL, *id, "is_leaf", is_leaf)?;
    }
    Ok(())
}

/// What settings and open projects would give to the next document.
fn is_chosen(tx: &mut Tx, id: i64) -> Res<bool> {
    let own = field(OF).eq(id);
    let open = own.clone().and(field("state").eq("open"));
    Ok(tx.count(first::MODEL, own)? > 0
        || tx.count(job::MODEL, open)? > 0
        || tx.count(SETTINGS, field(settings::COMMON).eq(id))? > 0)
}

/// Whether any document or setting stands on it.
fn is_used(tx: &mut Tx, id: i64) -> Res<bool> {
    for model in LINES {
        if tx.count(model, field(OF).eq(id))? > 0 {
            return Ok(true);
        }
    }
    Ok(is_chosen(tx, id)? || tx.count(job::MODEL, field(OF).eq(id))? > 0)
}

/// The lines would stand on a segment that is a sum of others.
fn check_parent(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if let Some(parent) = tx.link(MODEL, *id, "parent_id")?
            && is_used(tx, parent)?
        {
            let name = tx.text(MODEL, parent, "name")?;
            return Err(Error::Invalid(format!(
                "'{name}'에는 이미 문서나 설정이 있어 아래에 부문을 둘 수 없습니다. 새 위 부문을 만들어 나란히 두십시오."
            )));
        }
    }
    Ok(())
}

fn check_active(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.flag(MODEL, *id, "active")? {
            let is_below_archived = tx.link(MODEL, *id, "parent_id")?.is_some()
                && !tx.flag(MODEL, *id, "parent_id.active")?;
            if is_below_archived {
                let name = tx.text(MODEL, *id, "name")?;
                return Err(Error::Invalid(format!(
                    "'{name}'의 위 부문은 사용 중이어야 합니다."
                )));
            }
        } else if is_chosen(tx, *id)? {
            let name = tx.text(MODEL, *id, "name")?;
            return Err(Error::Invalid(format!(
                "'{name}'은(는) 처음 부문, 공통 부문이나 진행 중인 프로젝트에서 쓰고 있습니다. 먼저 다른 부문으로 바꾸십시오."
            )));
        }
    }
    Ok(())
}

fn keep_company(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let has_below = !tx.links(MODEL, *id, "child_ids")?.is_empty();
        if has_below || is_used(tx, *id)? {
            return Err(refuse(
                "문서나 아래 부문이 있는 부문의 '회사'는 바꿀 수 없습니다.",
            ));
        }
    }
    Ok(())
}
