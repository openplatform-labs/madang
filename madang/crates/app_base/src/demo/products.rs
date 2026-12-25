use crate::product::{ATTRIBUTE, CATEGORY, EXCLUSION, MODEL, OPTION, TEMPLATE, VALUE};
use crate::unit;
use mbase::{Dec, Error, Res};
use mkernel::*;
use std::collections::BTreeMap;

/// Key, name, key of the category above it.
const CATEGORIES: &[(&str, &str, &str)] = &[
    ("office", "사무용품", "goods"),
    ("paper", "종이", "office"),
    ("pen", "필기구", "office"),
    ("file", "정리용품", "office"),
    ("pack", "포장재", "goods"),
    ("device", "사무기기", "goods"),
];

/// Units that only make sense for these goods.
const UNITS: &[(&str, &str, i64)] = &[
    ("박스(5권)", "ream", 5),
    ("박스(12개)", "piece", 12),
    ("묶음(50개)", "piece", 50),
    ("박스(40롤)", "roll", 40),
];

/// Code, name, category, unit, selling price, cost.
type Row = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    i64,
    i64,
);

const GOODS: &[Row] = &[
    ("PAP-A4-75", "복사지 A4 75g", "paper", "ream", 5200, 3900),
    ("PAP-A4-80", "복사지 A4 80g", "paper", "ream", 5800, 4300),
    ("PAP-A3-75", "복사지 A3 75g", "paper", "ream", 10900, 8200),
    (
        "PAP-LBL-21",
        "라벨지 A4 21칸 100매",
        "paper",
        "piece",
        13500,
        9100,
    ),
    (
        "PAP-STK-76",
        "접착 메모지 76mm 5색",
        "paper",
        "piece",
        4500,
        2700,
    ),
    ("PEN-HB", "연필 HB", "pen", "piece", 500, 260),
    ("PEN-HI", "형광펜 5색 세트", "pen", "set", 4800, 2900),
    ("PEN-WB", "보드마커 검정", "pen", "piece", 1500, 850),
    ("PEN-ER", "지우개", "pen", "piece", 700, 320),
    ("FIL-CL", "클리어파일 20매", "file", "piece", 2300, 1250),
    ("FIL-RB", "링바인더 5cm", "file", "piece", 4900, 2950),
    ("FIL-PB", "문서 보관 상자", "file", "piece", 3900, 2200),
    ("FIL-ST", "스테이플러 소형", "file", "piece", 5500, 3100),
    ("FIL-SP", "스테이플 침 1,000개", "file", "piece", 800, 350),
    (
        "FIL-CLIP",
        "더블클립 25mm 12개입",
        "file",
        "piece",
        2000,
        1050,
    ),
    (
        "PCK-BX-S",
        "택배 상자 소 22×19×9cm",
        "pack",
        "piece",
        350,
        190,
    ),
    (
        "PCK-BX-M",
        "택배 상자 중 34×25×21cm",
        "pack",
        "piece",
        620,
        360,
    ),
    (
        "PCK-BX-L",
        "택배 상자 대 48×38×34cm",
        "pack",
        "piece",
        1250,
        760,
    ),
    (
        "PCK-TP-C",
        "투명 포장 테이프 50m",
        "pack",
        "roll",
        1600,
        880,
    ),
    (
        "PCK-TP-K",
        "종이 포장 테이프 50m",
        "pack",
        "roll",
        2900,
        1700,
    ),
    ("PCK-BW", "에어캡 50cm×50m", "pack", "roll", 14500, 9300),
    ("PCK-KP", "완충용 크라프트지", "pack", "kg", 2800, 1600),
    (
        "PCK-LBL",
        "감열 라벨 100×150mm 500매",
        "pack",
        "roll",
        9800,
        6400,
    ),
    ("DEV-LM", "라벨 프린터", "device", "piece", 189_000, 142_000),
    ("DEV-LA", "코팅기 A4", "device", "piece", 79000, 55000),
    ("DEV-PC", "문서 세단기", "device", "piece", 129_000, 93000),
    (
        "DEV-CAL",
        "탁상용 계산기 12자리",
        "device",
        "piece",
        15900,
        9800,
    ),
];

const SERVICES: &[Row] = &[
    ("SVC-DLV", "배송비", "service", "time", 3500, 0),
    ("SVC-PRT", "인쇄판 제작", "service", "time", 40000, 0),
];

/// Of the numbers that shops may give out themselves.
const BARCODES: &[(&str, &str)] = &[
    ("PAP-A4-75", "2000000000015"),
    ("PAP-A4-80", "2000000000022"),
    ("PAP-A3-75", "2000000000039"),
    ("PEN-HB", "2000000000046"),
    ("PCK-TP-C", "2000000000053"),
    ("PCK-BW", "2000000000060"),
    ("DEV-CAL", "2000000000077"),
];

/// An attribute with its values, and with the end that each gives to the code of a product.
type Choice = (&'static str, &'static [(&'static str, &'static str, i64)]);

const INK: Choice = (
    "색",
    &[("검정", "BK", 0), ("파랑", "BL", 0), ("빨강", "RD", 0)],
);
const TIP: Choice = ("굵기", &[("0.5mm", "05", 0), ("0.7mm", "07", 100)]);
const SIZE: Choice = (
    "크기",
    &[("소", "S", 0), ("중", "M", 150), ("대", "L", 350)],
);

pub(super) fn build(tx: &mut Tx) -> Res<()> {
    let mut categories = BTreeMap::new();
    for key in ["goods", "service"] {
        categories.insert(key, tx.xid(&format!("base.category/{key}"))?);
    }
    for (key, name, above) in CATEGORIES {
        let vals = vals! { "name" => *name, "parent_id" => known(&categories, above)? };
        categories.insert(*key, tx.create(CATEGORY, vals)?);
    }
    for (name, root, size) in UNITS {
        // The base unit of a unit, which may itself be one.
        let of = tx.xid(&format!("base.unit/{root}"))?;
        let root = tx.link(unit::MODEL, of, "root_id")?.unwrap_or(of);
        let size = tx
            .dec(unit::MODEL, of, "size")?
            .mul(Dec::from_int(*size)?)?;
        let vals = vals! { "name" => *name, "root_id" => root, "size" => size };
        tx.create(unit::MODEL, vals)?;
    }
    for (rows, kind) in [(GOODS, "goods"), (SERVICES, "service")] {
        for row in rows {
            let (code, _, _, _, _, cost) = *row;
            let vals = common(tx, &categories, row)?;
            let vals = vals.set("type", kind).set("code", code).set("cost", cost);
            tx.create(MODEL, vals)?;
        }
    }
    for (code, barcode) in BARCODES {
        let product = super::product(tx, code)?;
        tx.set(MODEL, product, "barcode", *barcode)?;
    }
    pens(tx, &categories)?;
    bags(tx, &categories)
}

/// Every ink in every width, except for one that nobody makes.
fn pens(tx: &mut Tx, categories: &BTreeMap<&str, i64>) -> Res<()> {
    let row = ("PEN-GEL", "젤 볼펜", "pen", "piece", 1200, 620);
    let vals = common(tx, categories, &row)?;
    // The products come from a hook, and at the end of an attempt all hooks have run.
    let pen = tx.attempt(|tx| {
        let pen = tx.create(TEMPLATE, vals)?;
        let inks = offer(tx, pen, &INK, true)?;
        let tips = offer(tx, pen, &TIP, true)?;
        if let Some((red, wide)) = inks.last().zip(tips.last()) {
            let vals = vals! { "template_id" => pen, "first_id" => *red, "second_id" => *wide };
            tx.create(EXCLUSION, vals)?;
        }
        Ok(pen)
    })?;
    name_variants(tx, pen, "PEN-GEL", &[INK, TIP], 620)
}

/// Three sizes. The print is chosen with the order, so nobody keeps printed bags in stock.
fn bags(tx: &mut Tx, categories: &BTreeMap<&str, i64>) -> Res<()> {
    let row = ("PCK-BAG", "종이 쇼핑백", "pack", "piece", 450, 210);
    let vals = common(tx, categories, &row)?;
    let bag = tx.attempt(|tx| {
        let bag = tx.create(TEMPLATE, vals)?;
        offer(tx, bag, &SIZE, true)?;
        let print: Choice = ("인쇄", &[("1도 로고", "", 300), ("컬러 로고", "", 700)]);
        offer(tx, bag, &print, false)?;
        Ok(bag)
    })?;
    name_variants(tx, bag, "PCK-BAG", &[SIZE], 210)
}

fn common(tx: &mut Tx, categories: &BTreeMap<&str, i64>, row: &Row) -> Res<Vals> {
    let (_, name, category, unit, price, _) = *row;
    Ok(vals! {
        "name" => name,
        "category_id" => known(categories, category)?,
        "unit_id" => tx.xid(&format!("base.unit/{unit}"))?,
        "list_price" => price,
    })
}

fn known(categories: &BTreeMap<&str, i64>, key: &str) -> Res<i64> {
    let found = categories.get(key).copied();
    found.ok_or_else(|| Error::Bug(format!("the demo has no category {key}")))
}

fn offer(tx: &mut Tx, template: i64, choice: &Choice, makes_variants: bool) -> Res<Vec<i64>> {
    let (name, values) = *choice;
    let vals = vals! {
        "name" => name,
        "makes_variants" => makes_variants,
        "sequence" => tx.count(ATTRIBUTE, Domain::All)?,
    };
    let attribute = tx.create(ATTRIBUTE, vals)?;
    let mut rows = Vec::new();
    for (place, (value, _, extra)) in values.iter().enumerate() {
        let vals = vals! {
            "attribute_id" => attribute,
            "name" => *value,
            "extra" => *extra,
            "sequence" => place,
        };
        let value = tx.create(VALUE, vals)?;
        rows.push(vals! { "template_id" => template, "value_id" => value });
    }
    tx.create_many(OPTION, rows)
}

/// Gives the products codes that say what they are.
fn name_variants(tx: &mut Tx, template: i64, code: &str, choices: &[Choice], cost: i64) -> Res<()> {
    let mut ends = BTreeMap::new();
    for (_, values) in choices {
        for (name, end, _) in *values {
            ends.insert(*name, *end);
        }
    }
    for product in tx.search(MODEL, field("template_id").eq(template))? {
        let mut code = code.to_string();
        for name in tx.text(MODEL, product, "option_text")?.split(", ") {
            code = format!("{code}-{}", ends.get(name).copied().unwrap_or(""));
        }
        tx.write(MODEL, &[product], vals! { "code" => code, "cost" => cost })?;
    }
    Ok(())
}
