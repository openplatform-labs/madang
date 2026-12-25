//! Lots and serial numbers. A serial number is a lot of one piece.

use crate::{MANAGER, USER, line, quant, refuse};
use app_base::product;
use mbase::Res;
use mkernel::*;

pub const MODEL: &str = "stock.lot";

/// How the goods of a product are told apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tracking {
    None,
    Lot,
    Serial,
}

pub(crate) const TRACKING: [(&str, &str); 3] = [
    ("none", "수량만"),
    ("lot", "로트별"),
    ("serial", "일련번호별"),
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "로트")
        .field("name", text("로트·일련번호").required().indexed())
        .field(
            "product_id",
            many2one("상품", product::MODEL)
                .required()
                .limit_to(field("tracking").is_in(["lot", "serial"])),
        )
        .field(
            "company_id",
            many2one("회사", "res.company")
                .required()
                .default(my_company()),
        )
        .field("note", text("메모"))
        .search_by(&["name"])
        .order("name, id")
        .unique(
            &["product_id", "name", "company_id"],
            "이 상품의 같은 번호가 이미 있습니다.",
        )
        .constraint(&["name"], check_name)
        .on_change(&["product_id", "company_id"], keep_product)
        .permit(USER, "cru", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies())
        .done()
}

pub fn tracking(tx: &mut Tx, product: i64) -> Res<Tracking> {
    let kind = tx.sudo(|tx| tx.text(product::MODEL, product, "tracking"))?;
    Ok(match kind.as_str() {
        "lot" => Tracking::Lot,
        "serial" => Tracking::Serial,
        _ => Tracking::None,
    })
}

pub fn find(tx: &mut Tx, product: i64, company: i64, name: &str) -> Res<Option<i64>> {
    let own = field("product_id")
        .eq(product)
        .and(field("name").eq(name))
        .and(field("company_id").eq(company));
    tx.sudo(|tx| tx.find(MODEL, own))
}

/// The lot of this name, made if it is new.
pub fn find_or_create(tx: &mut Tx, product: i64, company: i64, name: &str) -> Res<i64> {
    if let Some(found) = find(tx, product, company, name)? {
        return Ok(found);
    }
    let vals = vals! { "product_id" => product, "company_id" => company, "name" => name };
    tx.sudo(|tx| tx.create(MODEL, vals))
}

/// A comma separates the numbers of a list and `=` a number from its quantity.
fn check_name(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let name = tx.text(MODEL, *id, "name")?;
        if name.contains([',', '=', '\n']) || name.trim() != name {
            return Err(refuse(
                "'로트·일련번호'에는 쉼표와 등호, 앞뒤 빈칸을 쓸 수 없습니다.",
            ));
        }
    }
    Ok(())
}

fn keep_product(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let used = field("lot_id").is_in(ids.to_vec());
    if tx.find(line::MODEL, used)?.is_some() {
        return Err(refuse(
            "입출고가 있는 번호의 상품과 회사는 바꿀 수 없습니다.",
        ));
    }
    Ok(())
}

pub(crate) fn extend(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .field("quant_ids", one2many("재고", quant::MODEL, "lot_id"))
        .field("line_ids", one2many("입출고 내역", line::MODEL, "lot_id"))
        .field(
            "quantity",
            decimal("남은 수량")
                .compute(quantity, &["quant_ids.quantity"])
                .stored(),
        )
        .field("unit_id", related("단위", "product_id.unit_id"))
        .done()
}

fn quantity(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let quants = tx.links(MODEL, *id, "quant_ids")?;
        let left = tx.sum(quant::MODEL, &quants, "quantity")?;
        tx.assign(MODEL, *id, "quantity", left)?;
    }
    Ok(())
}
