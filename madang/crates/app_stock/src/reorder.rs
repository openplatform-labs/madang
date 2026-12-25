//! Reorder rules: when the forecast of a product falls below the least that shall be there, how much to order.

use crate::{MANAGER, USER, levels, moves, quant, refuse, warehouse};
use app_base::{limit, product};
use mbase::{Dec, Res, Round};
use mkernel::*;

pub const MODEL: &str = "stock.reorder";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "보충 규칙")
        .field(
            "product_id",
            many2one("상품", product::MODEL)
                .required()
                .limit_to(field("is_stocked").eq(true)),
        )
        .field(
            "warehouse_id",
            many2one("창고", warehouse::MODEL)
                .required()
                .default_with(warehouse::default_warehouse),
        )
        .field(
            "company_id",
            related("회사", "warehouse_id.company_id").stored(),
        )
        .field("unit_id", related("단위", "product_id.unit_id"))
        .field(
            "min",
            decimal("최소")
                .tracked()
                .help("예상 재고가 이보다 적어지면 주문할 때입니다."),
        )
        .field(
            "max",
            decimal("최대")
                .tracked()
                .help("주문할 때는 예상 재고가 이만큼 되도록 채웁니다."),
        )
        .field(
            "multiple",
            decimal("묶음 수량")
                .tracked()
                .help("이 수량의 배수로만 주문합니다. 비워 두면 따지지 않습니다."),
        )
        .field(
            "planned",
            decimal("주문 중")
                .readonly()
                .no_copy()
                .help("아직 확정하지 않은 구매 요청의 수량입니다."),
        )
        .field("on_hand", decimal("보유").stored())
        .field("free", decimal("가용").stored())
        .field(
            "forecast",
            decimal("예상 재고")
                .stored()
                .help("보유에 입고 예정을 더하고 출고 예정을 뺀 수량입니다."),
        )
        .compute_reading(
            &["on_hand", "free", "forecast"],
            forecast,
            &[
                "warehouse_id",
                "product_id.quant_ids.quantity",
                "product_id.quant_ids.reserved",
                "product_id.quant_ids.warehouse_id",
                "product_id.move_ids.state",
                "product_id.move_ids.needed",
            ],
            &[
                quant::MODEL,
                moves::MODEL,
                crate::location::MODEL,
                "product_id.is_stocked",
                // Groups come with the names of what they are about.
                "product_id.label",
            ],
        )
        .field(
            "suggested",
            decimal("주문할 수량")
                .compute(
                    suggested,
                    &["min", "max", "multiple", "planned", "forecast", "active"],
                )
                .stored(),
        )
        .field(
            "brief",
            text("주문할 것").compute(brief, &["suggested", "unit_id.name", "warehouse_id.name"]),
        )
        .field("active", boolean("사용").default(true))
        .field("label", related("이름", "product_id.label").stored())
        .title("label")
        .order("product_id, warehouse_id")
        .search_by(&["product_id.label", "product_id.barcode"])
        .unique(
            &["product_id", "warehouse_id"],
            "이 창고에는 같은 상품의 보충 규칙이 이미 있습니다.",
        )
        .constraint(&["min", "max", "multiple"], check_limits)
        .permit(USER, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies())
        .logged()
        .done()?;
    b.extend(product::MODEL)
        .field("reorder_ids", one2many("보충 규칙", MODEL, "product_id"))
        .done()
}

/// What a rule wants to be ordered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Need {
    pub rule: i64,
    pub product: i64,
    pub warehouse: i64,
    /// In the unit in which the product is counted.
    pub quantity: Dec,
}

/// What the rules of the current company want to be ordered now, in one warehouse or in all.
pub fn needs(tx: &mut Tx, warehouse: Option<i64>) -> Res<Vec<Need>> {
    let company = tx.company();
    let mut short = field("company_id")
        .eq(company)
        .and(field("suggested").gt(Dec::ZERO));
    if let Some(warehouse) = warehouse {
        short = short.and(field("warehouse_id").eq(warehouse));
    }
    tx.sudo(|tx| {
        let mut needs = Vec::new();
        for rule in tx.search(MODEL, short)? {
            let product = tx.link(MODEL, rule, "product_id")?;
            let own = tx.link(MODEL, rule, "warehouse_id")?;
            if let Some((product, warehouse)) = product.zip(own) {
                needs.push(Need {
                    rule,
                    product,
                    warehouse,
                    quantity: tx.dec(MODEL, rule, "suggested")?,
                });
            }
        }
        Ok(needs)
    })
}

fn forecast(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let product = tx.link(MODEL, *id, "product_id")?;
        let warehouse = tx.link(MODEL, *id, "warehouse_id")?;
        let Some((product, warehouse)) = product.zip(warehouse) else {
            continue;
        };
        let levels = levels::of(tx, product, Some(warehouse))?;
        tx.assign(MODEL, *id, "on_hand", levels.on_hand)?;
        tx.assign(MODEL, *id, "free", levels.free)?;
        tx.assign(MODEL, *id, "forecast", levels.forecast()?)?;
    }
    Ok(())
}

fn suggested(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let there = tx.dec(MODEL, *id, "forecast")?;
        let there = there.add(tx.dec(MODEL, *id, "planned")?)?;
        let min = tx.dec(MODEL, *id, "min")?;
        let max = tx.dec(MODEL, *id, "max")?.max(min);
        let mut quantity = Dec::ZERO;
        if tx.flag(MODEL, *id, "active")? && there < min {
            quantity = max.sub(there)?;
            let multiple = tx.dec(MODEL, *id, "multiple")?;
            if multiple.is_positive() {
                quantity = quantity.round_step(multiple, Round::Up)?;
            }
        }
        tx.assign(MODEL, *id, "suggested", quantity)?;
    }
    Ok(())
}

fn brief(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let quantity = tx.dec(MODEL, *id, "suggested")?.shown();
        let unit = tx.text(MODEL, *id, "unit_id.name")?;
        let warehouse = tx.text(MODEL, *id, "warehouse_id.name")?;
        let text = format!("주문할 수량 {quantity} {unit} · {warehouse}");
        tx.assign(MODEL, *id, "brief", text)?;
    }
    Ok(())
}

fn check_limits(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        for (name, label) in [("min", "최소"), ("max", "최대"), ("multiple", "묶음 수량")] {
            limit::check(tx, MODEL, *id, &[(name, label)])?;
            if tx.dec(MODEL, *id, name)?.is_negative() {
                return Err(refuse(&format!("'{label}'은(는) 0보다 작을 수 없습니다.")));
            }
        }
        if tx.dec(MODEL, *id, "max")? < tx.dec(MODEL, *id, "min")? {
            return Err(refuse("'최대'는 최소보다 적을 수 없습니다."));
        }
    }
    Ok(())
}
