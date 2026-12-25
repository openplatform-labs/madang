//! Places. Goods are counted only in our own ones, `internal` and `transit`. The others stand for what is outside: the
//! vendors, the customers and what gets lost.

use crate::{MANAGER, USER, line, quant, refuse, warehouse};
use mbase::Res;
use mkernel::*;

pub const MODEL: &str = "stock.location";

const KINDS: [(&str, &str); 6] = [
    ("internal", "보관"),
    ("view", "묶음"),
    ("supplier", "공급처"),
    ("customer", "고객"),
    ("loss", "재고 차이"),
    ("transit", "운송 중"),
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "위치")
        .field("name", text("이름").required())
        .field(
            "kind",
            choice("종류", &KINDS)
                .required()
                .default("internal")
                .help("보관과 운송 중인 위치의 물건만 우리 재고로 셉니다."),
        )
        .field(
            "parent_id",
            many2one("상위 위치", MODEL)
                .on_delete_restrict()
                .limit_to(field("kind").is_in(["view", "internal"])),
        )
        .field("child_ids", one2many("하위 위치", MODEL, "parent_id"))
        .field(
            "company_id",
            many2one("회사", "res.company").default(my_company()),
        )
        .field(
            "full_name",
            text("위치")
                .compute(full_name, &["name", "parent_id.full_name"])
                .stored()
                .recursive(),
        )
        .field(
            "is_counted",
            boolean("재고로 셈").compute(is_counted, &["kind"]).stored(),
        )
        .field("active", boolean("사용").default(true))
        .title("full_name")
        .order("full_name")
        .parent("parent_id")
        .constraint(
            &[
                "kind",
                "company_id",
                "parent_id.company_id",
                "parent_id.kind",
            ],
            check_place,
        )
        .on_change(&["kind", "company_id"], keep_kind)
        .on_change(&["active"], keep_active)
        .permit(USER, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies_or_shared())
        .done()
}

/// The places outside, which all companies share.
pub(crate) fn seed(tx: &mut Tx) -> Res<()> {
    for (key, name, kind) in [
        ("stock.supplier", "공급처", "supplier"),
        ("stock.customer", "고객", "customer"),
        ("stock.loss", "실사 차이", "loss"),
        ("stock.scrap", "폐기", "loss"),
    ] {
        let vals = vals! { "name" => name, "kind" => kind, "company_id" => Value::Null };
        tx.seed(key, MODEL, vals)?;
    }
    Ok(())
}

/// Where goods come from that we buy.
pub fn supplier(tx: &Tx) -> Res<i64> {
    tx.xid("stock.supplier")
}

/// Where goods go that we sell.
pub fn customer(tx: &Tx) -> Res<i64> {
    tx.xid("stock.customer")
}

/// The other side of a difference that a count found.
pub fn loss(tx: &Tx) -> Res<i64> {
    tx.xid("stock.loss")
}

/// Where goods go that are thrown away.
pub fn scrap(tx: &Tx) -> Res<i64> {
    tx.xid("stock.scrap")
}

fn full_name(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = tx.text(MODEL, *id, "name")?;
        let above = tx.text(MODEL, *id, "parent_id.full_name")?;
        let name = if above.is_empty() {
            own
        } else {
            format!("{above}/{own}")
        };
        tx.assign(MODEL, *id, "full_name", name)?;
    }
    Ok(())
}

fn is_counted(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let kind = tx.text(MODEL, *id, "kind")?;
        let is_counted = kind == "internal" || kind == "transit";
        tx.assign(MODEL, *id, "is_counted", is_counted)?;
    }
    Ok(())
}

fn check_place(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_ours =
            ["internal", "view", "transit"].contains(&tx.text(MODEL, *id, "kind")?.as_str());
        let company = tx.link(MODEL, *id, "company_id")?;
        if is_ours && company.is_none() {
            return Err(refuse(
                "'회사'를 정하십시오. 우리 재고는 한 회사의 것입니다.",
            ));
        }
        if tx.link(MODEL, *id, "parent_id")?.is_some() {
            if !is_ours {
                return Err(refuse("'상위 위치'는 우리 위치에만 정합니다."));
            }
            if tx.link(MODEL, *id, "parent_id.company_id")? != company {
                return Err(refuse("'상위 위치'의 회사가 다릅니다."));
            }
        }
    }
    Ok(())
}

fn is_used(tx: &mut Tx, id: i64) -> Res<bool> {
    let lines = field("source_id").eq(id).or(field("target_id").eq(id));
    Ok(tx.find(line::MODEL, lines)?.is_some()
        || tx
            .find(quant::MODEL, field("location_id").eq(id))?
            .is_some()
        || warehouse::owner(tx, id)?.is_some())
}

/// What went through a place was counted as coming from its kind and as the stock of its company.
fn keep_kind(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if is_used(tx, *id)? {
            return Err(refuse(
                "입출고가 있거나 창고가 쓰는 위치의 종류와 회사는 바꿀 수 없습니다. 새 위치를 만드십시오.",
            ));
        }
    }
    Ok(())
}

fn keep_active(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.flag(MODEL, *id, "active")? {
            continue;
        }
        let name = tx.text(MODEL, *id, "full_name")?;
        if tx
            .find(quant::MODEL, field("location_id").child_of(*id))?
            .is_some()
        {
            return Err(refuse(&format!(
                "'{name}'에 재고가 있어 보관할 수 없습니다. 먼저 다른 위치로 옮기십시오."
            )));
        }
        let open = field("state")
            .is_in(crate::state::OPEN)
            .and(field("source_id").eq(*id).or(field("target_id").eq(*id)));
        if tx.find(crate::moves::MODEL, open)?.is_some() {
            return Err(refuse(&format!(
                "'{name}'을(를) 쓰는 입출고가 남아 있어 보관할 수 없습니다."
            )));
        }
        if let Some(owner) = warehouse::owner(tx, *id)?
            && tx.flag(warehouse::MODEL, owner, "active")?
        {
            return Err(refuse(&format!(
                "'{name}'은(는) 창고가 쓰는 위치입니다. 창고를 보관하면 함께 보관됩니다."
            )));
        }
    }
    Ok(())
}
