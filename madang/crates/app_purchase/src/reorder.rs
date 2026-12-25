//! What the warehouse lacks becomes requests to the vendors.

use crate::{USER, line, must, order, refuse, work};
use app_base::{partner, product, unit, vendor};
use app_stock::reorder::{self, MODEL, Need};
use mbase::{Dec, Res, Round};
use mkernel::*;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .change("planned", |f| {
            f.compute(
                planned,
                &[
                    "warehouse_id",
                    "product_id.purchase_line_ids.needed",
                    "product_id.purchase_line_ids.state",
                    "product_id.purchase_line_ids.warehouse_id",
                ],
            )
            .stored()
        })
        .field(
            "vendor_id",
            many2one("공급처", partner::MODEL)
                .compute(vendor_of, &["product_id", "suggested"])
                .reads(vendor::READS),
        )
        .action(
            Action::new("order", "발주 초안에 담기", order_action)
                .visible_when(field("suggested").gt(0))
                .groups(&[USER])
                .read_only(),
        )
        .done()
}

/// What requests that aren't ordered yet will bring.
fn planned(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let warehouse = tx.link(MODEL, *id, "warehouse_id")?;
        let mut sum = Dec::ZERO;
        for own in tx.links(MODEL, *id, "product_id.purchase_line_ids")? {
            let state = tx.text(line::MODEL, own, "state")?;
            let is_asked = matches!(state.as_str(), "draft" | "sent" | "to_approve");
            if is_asked && tx.link(line::MODEL, own, "warehouse_id")? == warehouse {
                sum = sum.add(tx.dec(line::MODEL, own, "needed")?)?;
            }
        }
        tx.assign(MODEL, *id, "planned", sum)?;
    }
    Ok(())
}

fn vendor_of(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut found = None;
        if let Some(product) = tx.link(MODEL, *id, "product_id")? {
            let quantity = tx.dec(MODEL, *id, "suggested")?.max(Dec::ONE);
            found = offer(tx, product, quantity)?.map(|offer| offer.vendor);
        }
        tx.assign(MODEL, *id, "vendor_id", found)?;
    }
    Ok(())
}

/// Who sells so much of a product. If all want to sell more at once, the first one that sells it at all.
fn offer(tx: &mut Tx, product: i64, quantity: Dec) -> Res<Option<vendor::VendorPrice>> {
    let own = must(tx.link(product::MODEL, product, "unit_id")?, "단위")?;
    let mut want = vendor::Want {
        vendor: None,
        product,
        quantity,
        unit: own,
        date: tx.today(),
    };
    let found = vendor::choose(tx, &want)?;
    if found.is_some() {
        return Ok(found);
    }
    let template = tx.link(product::MODEL, product, "template_id")?;
    for row in tx.search(vendor::MODEL, field("template_id").eq(template))? {
        want.quantity = tx.dec(vendor::MODEL, row, "min_quantity")?;
        want.unit = tx.link(vendor::MODEL, row, "unit_id")?.unwrap_or(own);
        want.vendor = tx.link(vendor::MODEL, row, "partner_id")?;
        let found = vendor::choose(tx, &want)?;
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(None)
}

/// What came of asking the vendors for what is missing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Asked {
    /// The drafts that got something.
    pub orders: Vec<i64>,
    /// Products that nobody sells to us.
    pub without_vendor: Vec<i64>,
}

/// Puts these needs of `app_stock::reorder` on drafts, one for each vendor, currency and warehouse. A draft that is there
/// already takes them too, and more of the same product is one line with the price for all of it. The caller has checked
/// that the user may order.
pub fn ask(tx: &mut Tx, needs: &[Need]) -> Res<Asked> {
    work(tx, |tx| {
        let mut asked = Asked::default();
        for need in needs {
            let company = tx.link(MODEL, need.rule, "company_id")?;
            let order = tx.in_company(company, |tx| ask_one(tx, need))?;
            match order {
                Some(order) if !asked.orders.contains(&order) => asked.orders.push(order),
                Some(_) => {}
                None => asked.without_vendor.push(need.product),
            }
        }
        Ok(asked)
    })
}

fn ask_one(tx: &mut Tx, need: &Need) -> Res<Option<i64>> {
    let Some(offer) = offer(tx, need.product, need.quantity)? else {
        return Ok(None);
    };
    let vendor = tx.link(partner::MODEL, offer.vendor, "commercial_id")?;
    let vendor = vendor.unwrap_or(offer.vendor);
    let currency = tx.link(partner::MODEL, vendor, "purchase_currency_id")?;
    let currency = currency.unwrap_or(offer.currency);
    let company = tx.company();
    let same = field("state")
        .eq("draft")
        .and(field("partner_id").eq(vendor))
        .and(field("currency_id").eq(currency))
        .and(field("warehouse_id").eq(need.warehouse))
        .and(field("company_id").eq(company));
    let order = match tx.find(order::MODEL, same)? {
        Some(order) => order,
        None => tx.create(
            order::MODEL,
            vals! {
                "partner_id" => vendor,
                "currency_id" => currency,
                "warehouse_id" => need.warehouse,
                "company_id" => company,
                "origin" => "보충 제안",
            },
        )?,
    };
    // Vendors sell in their own unit, so there may be a little more than is missing.
    let own = must(tx.link(product::MODEL, need.product, "unit_id")?, "단위")?;
    let unit = tx.link(vendor::MODEL, offer.id, "unit_id")?.unwrap_or(own);
    let least = tx.dec(vendor::MODEL, offer.id, "min_quantity")?;
    let known = field("order_id")
        .eq(order)
        .and(field("product_id").eq(need.product));
    if let Some(line) = tx.find(line::MODEL, known)? {
        let unit = tx.link(line::MODEL, line, "unit_id")?.unwrap_or(own);
        let more = unit::convert(tx, need.quantity, own, unit, Round::Up)?;
        let sum = tx.dec(line::MODEL, line, "quantity")?.add(more)?;
        tx.set(line::MODEL, line, "quantity", sum)?;
        return Ok(Some(order));
    }
    let quantity = unit::convert(tx, need.quantity, own, unit, Round::Up)?;
    let place = tx.links(order::MODEL, order, "line_ids")?.len();
    let place = i64::try_from(place).unwrap_or(0).saturating_add(1);
    let vals = vals! {
        "order_id" => order,
        "product_id" => need.product,
        "unit_id" => unit,
        "quantity" => quantity.max(least),
        "sequence" => place.saturating_mul(10),
    };
    tx.create(line::MODEL, vals)?;
    Ok(Some(order))
}

fn order_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let mut needs = Vec::new();
    for need in reorder::needs(tx, None)? {
        if ids.contains(&need.rule) && tx.may_record(MODEL, need.rule, Access::Read)? {
            needs.push(need);
        }
    }
    if needs.is_empty() {
        return Err(refuse("지금 주문할 것이 없습니다."));
    }
    let asked = ask(tx, &needs)?;
    let mut names = Vec::new();
    for product in &asked.without_vendor {
        names.push(tx.label(product::MODEL, *product)?);
    }
    let names = names.join(", ");
    if asked.orders.is_empty() {
        return Err(refuse(&format!(
            "공급처가 없는 상품입니다: {names}. 상품에 공급처 가격을 먼저 적으십시오."
        )));
    }
    if !names.is_empty() {
        tx.notice(&format!("공급처가 없어서 뺀 상품: {names}"));
    }
    Ok(match asked.orders.as_slice() {
        [one] => Outcome::open(order::MODEL, *one),
        many => Outcome::OpenList {
            model: order::MODEL.to_string(),
            domain: field("id").is_in(many.to_vec()),
            title: "보충할 발주".to_string(),
        },
    })
}
