//! How much there is of a product, and how much comes and goes.

use crate::{moves, quant, state};
use app_base::product;
use mbase::{Dec, Res};
use mkernel::*;
use std::collections::BTreeMap;

/// In the unit in which the product is counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Levels {
    pub on_hand: Dec,
    /// Set aside for what is confirmed.
    pub reserved: Dec,
    /// On hand and not set aside.
    pub free: Dec,
    /// Confirmed and still to arrive.
    pub coming: Dec,
    /// Confirmed and still to leave, whether set aside or not.
    pub going: Dec,
}

impl Levels {
    /// What will be there when everything that is confirmed has come and gone.
    pub fn forecast(&self) -> Res<Dec> {
        self.on_hand.add(self.coming)?.sub(self.going)
    }
}

/// The levels of one product in one warehouse, or in all warehouses of the current company.
pub fn of(tx: &mut Tx, product: i64, warehouse: Option<i64>) -> Res<Levels> {
    let all = of_all(tx, &[product], warehouse)?;
    Ok(all.get(&product).copied().unwrap_or_default())
}

/// The same for many products at once. Every product of `products` has an entry.
pub fn of_all(tx: &mut Tx, products: &[i64], warehouse: Option<i64>) -> Res<BTreeMap<i64, Levels>> {
    let company = tx.company();
    let here = |end: &str| {
        let kind = field(&path(end, "kind")).eq("internal");
        match warehouse {
            Some(warehouse) => kind.and(field(&path(end, "warehouse_id")).eq(warehouse)),
            None => kind.and(field(&path(end, "company_id")).eq(company)),
        }
    };
    let wanted = field("product_id").is_in(products.to_vec());
    let mut levels = BTreeMap::new();
    for product in products {
        levels.insert(*product, Levels::default());
    }
    tx.sudo(|tx| {
        let stock = wanted.clone().and(here("location_id"));
        for (product, sums) in sums(tx, quant::MODEL, stock, &["quantity", "reserved", "free"])? {
            if let Some(own) = levels.get_mut(&product)
                && let [on_hand, reserved, free] = sums.as_slice()
            {
                (own.on_hand, own.reserved, own.free) = (*on_hand, *reserved, *free);
            }
        }
        let open = wanted
            .and(field("state").is_in(state::OPEN))
            .and(field("product_id.is_stocked").eq(true));
        let (from, to) = (here("source_id"), here("target_id"));
        let coming = open.clone().and(to.clone()).and(from.clone().negate());
        for (product, sums) in sums(tx, moves::MODEL, coming, &["needed"])? {
            if let Some(own) = levels.get_mut(&product) {
                own.coming = Dec::sum(&sums)?;
            }
        }
        let going = open.and(from).and(to.negate());
        for (product, sums) in sums(tx, moves::MODEL, going, &["needed"])? {
            if let Some(own) = levels.get_mut(&product) {
                own.going = Dec::sum(&sums)?;
            }
        }
        Ok(())
    })?;
    Ok(levels)
}

fn path(end: &str, name: &str) -> String {
    format!("{end}.{name}")
}

fn sums(tx: &mut Tx, model: &str, domain: Domain, names: &[&str]) -> Res<Vec<(i64, Vec<Dec>)>> {
    let mut found = Vec::new();
    for group in tx.group(model, domain, &["product_id"], names)? {
        if let Some(product) = group.keys.first().and_then(|key| key.as_ref_id()) {
            found.push((product, group.sums));
        }
    }
    Ok(found)
}

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(product::MODEL)
        .field(
            "on_hand",
            decimal("보유").help("지금 회사의 모든 창고에 있는 수량입니다."),
        )
        .field(
            "free",
            decimal("가용").help("보유한 것 중 예약하지 않은 수량입니다."),
        )
        .field("coming", decimal("입고 예정"))
        .field("going", decimal("출고 예정"))
        .field(
            "forecast",
            decimal("예상 재고").help("보유에 입고 예정을 더하고 출고 예정을 뺀 수량입니다."),
        )
        .compute(
            &["on_hand", "free", "coming", "going", "forecast"],
            fill,
            &["quant_ids.quantity", "quant_ids.reserved", "move_ids.state"],
        )
        .done()
}

fn fill(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for (id, levels) in of_all(tx, ids, None)? {
        tx.assign(product::MODEL, id, "on_hand", levels.on_hand)?;
        tx.assign(product::MODEL, id, "free", levels.free)?;
        tx.assign(product::MODEL, id, "coming", levels.coming)?;
        tx.assign(product::MODEL, id, "going", levels.going)?;
        tx.assign(product::MODEL, id, "forecast", levels.forecast()?)?;
    }
    Ok(())
}
