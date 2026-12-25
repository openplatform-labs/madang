use crate::{partner, pricelist, product, unit, vendor};
use mbase::{Dec, Res};
use mkernel::*;

/// Vendor, product, unit, minimum quantity, price, currency, days until it arrives.
type Row = (
    &'static str,
    &'static str,
    &'static str,
    i64,
    &'static str,
    &'static str,
    i64,
);

const VENDOR_PRICES: &[Row] = &[
    ("DV01", "PAP-A4-75", "박스(5권)", 1, "19500", "KRW", 2),
    ("DV01", "PAP-A4-75", "박스(5권)", 40, "18200", "KRW", 4),
    ("DV01", "PAP-A4-80", "박스(5권)", 1, "21500", "KRW", 2),
    ("DV01", "PAP-A3-75", "박스(5권)", 1, "41000", "KRW", 2),
    ("DV02", "PAP-A4-75", "", 1, "4150", "KRW", 1),
    ("DV02", "PAP-LBL-21", "", 1, "9100", "KRW", 1),
    ("DV02", "PEN-HB", "다스", 1, "3120", "KRW", 1),
    ("DV02", "PEN-HI", "", 1, "2900", "KRW", 1),
    ("DV02", "PEN-WB", "박스(12개)", 1, "10200", "KRW", 1),
    ("DV02", "PEN-ER", "", 20, "320", "KRW", 1),
    ("DV02", "FIL-CL", "", 1, "1250", "KRW", 1),
    ("DV02", "FIL-RB", "", 1, "2950", "KRW", 1),
    ("DV02", "FIL-PB", "", 1, "2200", "KRW", 1),
    ("DV02", "FIL-ST", "", 1, "3100", "KRW", 1),
    ("DV02", "FIL-SP", "", 10, "350", "KRW", 1),
    ("DV02", "FIL-CLIP", "", 1, "1050", "KRW", 1),
    ("DV02", "DEV-CAL", "", 1, "9800", "KRW", 2),
    ("DV03", "PCK-BX-S", "묶음(50개)", 4, "9500", "KRW", 3),
    ("DV03", "PCK-BX-M", "묶음(50개)", 2, "18000", "KRW", 3),
    ("DV03", "PCK-BX-L", "묶음(50개)", 1, "38000", "KRW", 3),
    ("DV03", "PCK-TP-C", "박스(40롤)", 1, "35200", "KRW", 3),
    ("DV03", "PCK-TP-K", "", 10, "1700", "KRW", 3),
    ("DV03", "PCK-BW", "", 1, "9300", "KRW", 3),
    ("DV03", "PCK-KP", "", 20, "1600", "KRW", 3),
    ("DV03", "PCK-LBL", "", 1, "6400", "KRW", 3),
    ("DV04", "DEV-LM", "", 5, "98.5", "USD", 30),
    ("DV05", "DEV-LA", "", 10, "272", "CNY", 21),
    ("DV05", "DEV-PC", "", 5, "468", "CNY", 21),
    ("DV05", "PCK-BAG-S", "", 1000, "0.95", "CNY", 21),
    ("DV06", "PEN-GEL-BK-05", "다스", 10, "780", "JPY", 14),
    ("DV06", "PAP-STK-76", "", 100, "285", "JPY", 14),
];

pub(super) fn build(tx: &mut Tx) -> Res<()> {
    let mut rows = Vec::new();
    for (seller, code, unit, quantity, price, currency, days) in VENDOR_PRICES {
        let id = super::product(tx, code)?;
        let mut vals = vals! {
            "partner_id" => super::partner(tx, seller)?,
            "template_id" => tx.link(product::MODEL, id, "template_id")?,
            "min_quantity" => *quantity,
            "price" => Dec::parse(price)?,
            "currency_id" => tx.xid(&format!("base.currency/{currency}"))?,
            "delay_days" => *days,
            "sequence" => rows.len(),
        };
        if !unit.is_empty() {
            vals.put("unit_id", tx.find(unit::MODEL, field("name").eq(*unit))?);
        }
        rows.push(vals);
    }
    tx.create_many(vendor::MODEL, rows)?;
    price_lists(tx)
}

fn price_lists(tx: &mut Tx) -> Res<()> {
    let won = tx.xid("base.currency/KRW")?;
    let dollar = tx.xid("base.currency/USD")?;
    let countries = vec![tx.xid("base.country/US")?, tx.xid("base.country/JP")?];
    let paper = tx.find(product::CATEGORY, field("name").eq("종이"))?;
    let pen = super::product(tx, "PEN-GEL-BK-05")?;
    let pen = tx.link(product::MODEL, pen, "template_id")?;
    let trade = tx.create(
        pricelist::MODEL,
        vals! {
            "name" => "도매 가격표",
            "currency_id" => won,
            "sequence" => 200,
            "rule_ids" => vec![
                Cmd::Create(vals! { "method" => "discount", "percent" => 7, "round" => 10 }),
                Cmd::Create(vals! {
                    "scope" => "category",
                    "category_id" => paper,
                    "min_quantity" => 50,
                    "method" => "discount",
                    "percent" => 12,
                    "round" => 10,
                }),
                Cmd::Create(vals! {
                    "scope" => "template",
                    "template_id" => pen,
                    "min_quantity" => 12,
                    "price" => 950,
                }),
            ],
        },
    )?;
    let best = tx.create(
        pricelist::MODEL,
        vals! {
            "name" => "우수 고객 가격표",
            "currency_id" => won,
            "sequence" => 210,
            "rule_ids" => vec![Cmd::Create(vals! {
                "method" => "discount",
                "base" => "pricelist",
                "base_pricelist_id" => trade,
                "percent" => 3,
            })],
        },
    )?;
    tx.create(
        pricelist::MODEL,
        vals! {
            "name" => "수출 가격표",
            "currency_id" => dollar,
            "country_ids" => countries,
            "sequence" => 300,
            "rule_ids" => vec![Cmd::Create(vals! {
                "method" => "markup",
                "base" => "cost",
                "percent" => 45,
                "round" => Dec::parse("0.05")?,
            })],
        },
    )?;
    for (code, list) in [("DC01", trade), ("DC04", best), ("DC02", trade)] {
        let id = super::partner(tx, code)?;
        tx.set(partner::MODEL, id, "pricelist_id", list)?;
    }
    Ok(())
}
