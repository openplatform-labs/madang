//! Warehouses. Each has one place where goods arrive, lie and leave. Smaller places can be made below it.

use crate::{MANAGER, USER, location, must, quant, refuse, state, transfer};
use app_base::partner;
use mbase::Res;
use mkernel::*;

pub const MODEL: &str = "stock.warehouse";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "창고")
        .field("name", text("이름").required())
        .field(
            "code",
            text("약칭").required().help("BS, ON처럼 짧게 적습니다."),
        )
        .field(
            "company_id",
            many2one("회사", "res.company")
                .required()
                .default(my_company()),
        )
        .field(
            "partner_id",
            many2one("주소", partner::MODEL)
                .on_delete_restrict()
                .help("비워 두면 회사의 주소입니다."),
        )
        .field(
            "view_id",
            many2one("전체 위치", location::MODEL)
                .on_delete_restrict()
                .readonly()
                .no_copy(),
        )
        .field(
            "stock_id",
            many2one("보관 위치", location::MODEL)
                .on_delete_restrict()
                .readonly()
                .no_copy(),
        )
        .field("sequence", integer("순서").default(10))
        .field("active", boolean("사용").default(true))
        .order("sequence, id")
        .search_by(&["name", "code"])
        .unique(
            &["company_id", "code"],
            "'약칭'이 같은 창고가 이미 있습니다.",
        )
        .on_create(make_places)
        .on_change(&["name"], name_places)
        .on_change(&["active"], follow_active)
        .on_change(&["company_id"], keep_company)
        .permit(USER, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies())
        .done()?;
    b.extend(location::MODEL)
        .field("own_warehouse_ids", one2many("창고", MODEL, "view_id"))
        .field(
            "warehouse_id",
            many2one("창고", MODEL)
                .compute(
                    warehouse_of,
                    &["own_warehouse_ids", "parent_id.warehouse_id"],
                )
                .stored()
                .recursive(),
        )
        .done()?;
    b.extend("res.company").on_create(first_of_company).done()
}

/// For companies from before this module.
pub(crate) fn seed(tx: &mut Tx) -> Res<()> {
    tx.seed_once("stock.warehouses", for_all_companies)
}

fn for_all_companies(tx: &mut Tx) -> Res<()> {
    let companies = tx.page("res.company", &Query::new(Domain::All).archived())?;
    first_of_company(tx, &companies)
}

/// The warehouse that a company uses if nobody says another one.
pub fn of_company(tx: &mut Tx, company: i64) -> Res<i64> {
    let own = tx.sudo(|tx| tx.find(MODEL, field("company_id").eq(company)))?;
    own.ok_or_else(|| refuse("이 회사에는 사용 중인 창고가 없습니다. 창고를 먼저 만드십시오."))
}

/// For the default of a warehouse field.
pub fn default_warehouse(tx: &mut Tx) -> Res<Value> {
    Ok(Value::from(own_warehouse(tx)?))
}

fn own_warehouse(tx: &mut Tx) -> Res<Option<i64>> {
    let Some(company) = tx.company() else {
        return Ok(None);
    };
    tx.sudo(|tx| tx.find(MODEL, field("company_id").eq(company)))
}

/// For the default of a place where goods lie.
pub(crate) fn usual_stock(tx: &mut Tx) -> Res<Value> {
    let place = match own_warehouse(tx)? {
        Some(warehouse) => Some(stock(tx, warehouse)?),
        None => None,
    };
    Ok(Value::from(place))
}

/// The place where the goods of this warehouse lie.
pub fn stock(tx: &mut Tx, warehouse: i64) -> Res<i64> {
    let stock = tx.sudo(|tx| tx.link(MODEL, warehouse, "stock_id"))?;
    must(stock, "보관 위치")
}

/// The warehouse whose own place this is.
pub(crate) fn owner(tx: &mut Tx, location: i64) -> Res<Option<i64>> {
    let own = field("view_id")
        .eq(location)
        .or(field("stock_id").eq(location));
    Ok(tx
        .page(MODEL, &Query::new(own).archived())?
        .first()
        .copied())
}

fn first_of_company(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = Query::new(field("company_id").eq(*id)).archived();
        if tx.page(MODEL, &own)?.is_empty() {
            let vals = vals! { "name" => "본사 창고", "code" => "BS", "company_id" => *id };
            tx.create(MODEL, vals)?;
        }
    }
    Ok(())
}

fn make_places(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.link(MODEL, *id, "view_id")?.is_some() {
            continue;
        }
        let company = tx.link(MODEL, *id, "company_id")?;
        let name = tx.text(MODEL, *id, "name")?;
        let view = vals! { "name" => name, "kind" => "view", "company_id" => company };
        let view = tx.create(location::MODEL, view)?;
        let stock = vals! { "name" => "보관", "parent_id" => view, "company_id" => company };
        let stock = tx.create(location::MODEL, stock)?;
        tx.write(
            MODEL,
            &[*id],
            vals! { "view_id" => view, "stock_id" => stock },
        )?;
    }
    Ok(())
}

fn name_places(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let name = tx.text(MODEL, *id, "name")?;
        if let Some(view) = tx.link(MODEL, *id, "view_id")? {
            tx.set(location::MODEL, view, "name", name)?;
        }
    }
    Ok(())
}

/// The places of a warehouse come and go with it.
fn follow_active(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_active = tx.flag(MODEL, *id, "active")?;
        let name = tx.text(MODEL, *id, "name")?;
        if !is_active {
            let left = field("warehouse_id").eq(*id);
            if tx.find(quant::MODEL, left)?.is_some() {
                return Err(refuse(&format!(
                    "'{name}'에 재고가 있어 보관할 수 없습니다. 먼저 다른 창고로 옮기십시오."
                )));
            }
            let open = field("warehouse_id")
                .eq(*id)
                .and(field("state").is_in(state::UNFINISHED));
            if tx.find(transfer::MODEL, open)?.is_some() {
                return Err(refuse(&format!(
                    "'{name}'에 끝나지 않은 입출고가 있어 보관할 수 없습니다."
                )));
            }
        }
        let Some(view) = tx.link(MODEL, *id, "view_id")? else {
            continue;
        };
        let below = Query::new(field("id").child_of(view)).archived();
        let places = tx.page(location::MODEL, &below)?;
        tx.write(location::MODEL, &places, vals! { "active" => is_active })?;
    }
    Ok(())
}

fn keep_company(_tx: &mut Tx, _ids: &[i64]) -> Res<()> {
    Err(refuse(
        "창고의 회사는 바꿀 수 없습니다. 그 회사에 새 창고를 만드십시오.",
    ))
}

fn warehouse_of(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = tx.links(location::MODEL, *id, "own_warehouse_ids")?;
        let found = match own.first() {
            Some(own) => Some(*own),
            None => tx.link(location::MODEL, *id, "parent_id.warehouse_id")?,
        };
        tx.assign(location::MODEL, *id, "warehouse_id", found)?;
    }
    Ok(())
}
