//! What has happened: the first count, then goods that came and went, with everything that goes wrong in a warehouse.

use super::shelves::{DOCK, MACHINES, PACKING, PAPER, shelf};
use super::{ago, plan};
use crate::complete::{self, Rest};
use crate::plan as plans;
use crate::transfer::Kind;
use crate::{count, location, moves, quant, returns, shift, warehouse};
use app_base::demo;
use mbase::{Date, Dec, Error, Res};
use mkernel::*;

/// Code, quantity, and what one costs if it is bought.
type Goods = &'static [(&'static str, i64, i64)];

/// Days ago, partner, on what ground, goods.
type Trip = (i32, &'static str, &'static str, Goods);

const FIRST_COUNT: &[(&str, &[(&str, i64)])] = &[
    (
        PAPER,
        &[
            ("PAP-A4-75", 160),
            ("PAP-A4-80", 80),
            ("PAP-A3-75", 24),
            ("PAP-LBL-21", 40),
            ("PAP-STK-76", 90),
            ("PEN-HB", 288),
            ("PEN-GEL-BK-05", 320),
            ("PEN-GEL-BL-05", 140),
            ("PEN-HI", 45),
            ("PEN-ER", 110),
            ("FIL-CL", 150),
            ("FIL-PB", 60),
            ("FIL-CLIP", 90),
        ],
    ),
    (
        PACKING,
        &[
            ("PCK-BX-S", 450),
            ("PCK-BX-M", 300),
            ("PCK-BX-L", 120),
            ("PCK-TP-C", 200),
            ("PCK-TP-K", 48),
            ("PCK-BW", 14),
            ("PCK-KP", 60),
        ],
    ),
    (MACHINES, &[("DEV-CAL", 30), ("DEV-LA", 6), ("DEV-PC", 4)]),
];

/// Before the late delivery. The lots are in `lots_of`.
const EARLY: &[(Kind, Trip)] = &[
    (
        Kind::In,
        (54, "DV03", "거래명세서 1187", &[("PCK-LBL", 40, 6400)]),
    ),
    (
        Kind::Out,
        (
            52,
            "DC01",
            "전화 주문",
            &[
                ("PAP-A4-75", 20, 0),
                ("PEN-GEL-BK-05", 48, 0),
                ("PAP-LBL-21", 5, 0),
            ],
        ),
    ),
    (
        Kind::Out,
        (
            50,
            "DC04",
            "정기 납품 10월",
            &[
                ("PCK-BX-S", 200, 0),
                ("PCK-BX-M", 100, 0),
                ("PCK-TP-C", 40, 0),
                ("PCK-LBL", 12, 0),
            ],
        ),
    ),
    (
        Kind::In,
        (48, "DV04", "Invoice PB-7731", &[("DEV-LM", 8, 138_500)]),
    ),
    (
        Kind::Out,
        (
            45,
            "DC02",
            "전화 주문",
            &[("PAP-A4-80", 30, 0), ("PAP-A3-75", 10, 0)],
        ),
    ),
    (
        Kind::In,
        (
            43,
            "DV03",
            "거래명세서 1203",
            &[("PCK-BX-S", 600, 188), ("PCK-BX-M", 200, 355)],
        ),
    ),
    (
        Kind::Out,
        (
            41,
            "DC07",
            "방문 수령",
            &[("PAP-A3-75", 8, 0), ("FIL-PB", 12, 0), ("DEV-LM", 1, 0)],
        ),
    ),
    (
        Kind::In,
        (37, "DV01", "거래명세서 0412", &[("PAP-A4-75", 200, 3640)]),
    ),
    (
        Kind::Out,
        (
            35,
            "DC08",
            "전화 주문",
            &[("PCK-BX-S", 150, 0), ("PCK-KP", 12, 0), ("PCK-BW", 2, 0)],
        ),
    ),
    (
        Kind::Out,
        (
            34,
            "DC06",
            "방문 수령",
            &[("PEN-HI", 20, 0), ("PAP-STK-76", 30, 0), ("PEN-ER", 40, 0)],
        ),
    ),
];

/// After it.
const LATE: &[(Kind, Trip)] = &[
    (
        Kind::In,
        (22, "DV03", "거래명세서 1251", &[("PCK-BX-L", 150, 745)]),
    ),
    (
        Kind::Out,
        (
            20,
            "DC05",
            "전화 주문",
            &[("PAP-A3-75", 4, 0), ("PAP-LBL-21", 6, 0), ("DEV-LA", 1, 0)],
        ),
    ),
    (
        Kind::Out,
        (
            17,
            "DC10",
            "방문 수령",
            &[("DEV-LM", 1, 0), ("PCK-LBL", 2, 0)],
        ),
    ),
    (
        Kind::In,
        (
            15,
            "DV02",
            "거래명세서 3390",
            &[
                ("PAP-LBL-21", 30, 9250),
                ("PEN-HI", 40, 2900),
                ("DEV-CAL", 20, 9900),
            ],
        ),
    ),
    (
        Kind::Out,
        (
            13,
            "DC02",
            "전화 주문",
            &[
                ("PAP-A4-75", 60, 0),
                ("PAP-A4-80", 30, 0),
                ("DEV-CAL", 5, 0),
            ],
        ),
    ),
    (
        Kind::In,
        (10, "DV03", "거래명세서 1288", &[("PCK-LBL", 30, 6550)]),
    ),
    (
        Kind::Out,
        (
            8,
            "DC04",
            "정기 납품 12월",
            &[
                ("PCK-BX-S", 250, 0),
                ("PCK-BX-M", 150, 0),
                ("PCK-TP-C", 60, 0),
                ("PCK-LBL", 30, 0),
            ],
        ),
    ),
    (
        Kind::Out,
        (
            6,
            "DC09",
            "전화 주문",
            &[("PCK-BW", 6, 0), ("PEN-GEL-BL-05", 24, 0), ("DEV-LM", 2, 0)],
        ),
    ),
    (
        Kind::Out,
        (
            3,
            "DC01",
            "전화 주문",
            &[("PAP-A4-75", 40, 0), ("PEN-HB", 72, 0), ("FIL-CL", 30, 0)],
        ),
    ),
];

pub(super) fn build(tx: &mut Tx) -> Res<()> {
    first_count(tx)?;
    for (kind, trip) in EARLY {
        travel(tx, *kind, trip)?;
    }
    // Their print was smeared.
    send_back(tx, "DV03", "PCK-BX-S", 50, 33)?;
    short_receipt(tx)?;
    let missing = short_delivery(tx)?;
    for (kind, trip) in LATE {
        travel(tx, *kind, trip)?;
        match trip.0 {
            22 => {
                let date = ago(tx, 21)?;
                complete::complete(tx, missing, date)?;
            }
            13 => came_back(tx)?,
            _ => {}
        }
    }
    let date = ago(tx, 2)?;
    found(tx, "PCK-TP-C", PACKING, 57, "포장하면서 쓴 것", date)?;
    found(tx, "PEN-ER", PAPER, 72, "세트에서 풀린 것", date)
}

fn first_count(tx: &mut Tx) -> Res<()> {
    let date = ago(tx, 56)?;
    for (place, goods) in FIRST_COUNT {
        for (code, quantity) in *goods {
            found(tx, code, place, *quantity, "시작 재고", date)?;
        }
    }
    Ok(())
}

/// Somebody counts, and it is booked.
fn found(tx: &mut Tx, code: &str, place: &str, counted: i64, note: &str, date: Date) -> Res<()> {
    let vals = vals! {
        "product_id" => demo::product(tx, code)?,
        "location_id" => shelf(tx, place)?,
        "counted" => counted,
        "note" => note,
        "date" => date,
        "user_id" => demo::user(tx, "stock")?,
    };
    let id = tx.create(count::MODEL, vals)?;
    count::enter(tx, id, Dec::from_int(counted)?)?;
    count::post(tx, id, date)
}

/// Everything goes as planned, on the day when it was planned.
fn travel(tx: &mut Tx, kind: Kind, trip: &Trip) -> Res<()> {
    let (days, _, origin, goods) = *trip;
    let date = ago(tx, days)?;
    let id = planned(tx, kind, trip)?;
    let mut entries = complete::planned(tx, id)?;
    if kind == Kind::In {
        for (entry, (code, quantity, _)) in entries.iter_mut().zip(goods) {
            entry.lots = lots_of(code, *quantity, origin)?;
        }
    }
    complete::complete_with(tx, id, &entries, Rest::Later, date)?;
    Ok(())
}

fn planned(tx: &mut Tx, kind: Kind, trip: &Trip) -> Res<i64> {
    let (days, partner, origin, goods) = *trip;
    let date = ago(tx, days)?;
    let plan = plan(tx, kind, partner, origin, date, goods)?;
    let id = plans::create(tx, &plan)?;
    id.ok_or_else(|| Error::Bug(format!("nothing to do for {origin}")))
}

/// The numbers on the goods that come in.
fn lots_of(code: &str, quantity: i64, origin: &str) -> Res<Vec<(String, Dec)>> {
    let mut lots = Vec::new();
    if code == "DEV-LM" {
        for number in 1..=quantity {
            lots.push((format!("LM26-{number:03}"), Dec::ONE));
        }
    } else if code == "PCK-LBL" {
        let lot = if origin.ends_with("1187") {
            "L2610-A"
        } else {
            "L2612-A"
        };
        lots.push((lot.to_string(), Dec::from_int(quantity)?));
    }
    Ok(lots)
}

/// The wholesaler had only half of the pencils. The others came some days later.
fn short_receipt(tx: &mut Tx) -> Res<()> {
    let trip = (
        31,
        "DV02",
        "거래명세서 3318",
        &[
            ("PEN-HB", 240, 260),
            ("FIL-CL", 100, 1230),
            ("PEN-ER", 60, 320),
        ][..],
    );
    let id = planned(tx, Kind::In, &trip)?;
    let later = partly(tx, id, "PEN-HB", 120, 31)?;
    let date = ago(tx, 28)?;
    complete::complete(tx, later, date)
}

/// The shop wanted more large boxes than there were. The rest goes as soon as the vendor has sent some.
fn short_delivery(tx: &mut Tx) -> Res<i64> {
    let trip = (
        27,
        "DC04",
        "정기 납품 11월",
        &[
            ("PCK-BX-S", 200, 0),
            ("PCK-BX-L", 150, 0),
            ("PCK-TP-C", 40, 0),
        ][..],
    );
    let id = planned(tx, Kind::Out, &trip)?;
    partly(tx, id, "PCK-BX-L", 110, 27)
}

/// Everything as planned but for one product. The result is what stays open.
fn partly(tx: &mut Tx, transfer: i64, code: &str, quantity: i64, days: i32) -> Res<i64> {
    let product = demo::product(tx, code)?;
    let mut entries = complete::planned(tx, transfer)?;
    for entry in &mut entries {
        if tx.link(moves::MODEL, entry.move_id, "product_id")? == Some(product) {
            entry.quantity = Dec::from_int(quantity)?;
        }
    }
    let date = ago(tx, days)?;
    let later = complete::complete_with(tx, transfer, &entries, Rest::Later, date)?;
    later.ok_or_else(|| Error::Bug("nothing is left for later".to_string()))
}

/// Two sets of markers have leaked and are thrown away. A printer has to be looked at first.
fn came_back(tx: &mut Tx) -> Res<()> {
    let date = ago(tx, 12)?;
    send_back(tx, "DC06", "PEN-HI", 2, 12)?;
    let markers = just_back(tx, "PEN-HI")?;
    let scrap = location::scrap(tx)?;
    shift::shift(tx, markers, scrap, Dec::from_int(2)?, date, "잉크가 샘")?;
    send_back(tx, "DC10", "DEV-LM", 1, 12)?;
    let printer = just_back(tx, "DEV-LM")?;
    let dock = shelf(tx, DOCK)?;
    shift::shift(tx, printer, dock, Dec::ONE, date, "전원이 가끔 꺼진다고 함")?;
    Ok(())
}

/// Some of what went to a customer or came from a vendor goes back.
fn send_back(tx: &mut Tx, partner: &str, code: &str, quantity: i64, days: i32) -> Res<()> {
    let sent = field("product_id")
        .eq(demo::product(tx, code)?)
        .and(field("transfer_id.partner_id").eq(demo::partner(tx, partner)?))
        .and(field("state").eq("done"));
    let Some(sent) = tx.find(moves::MODEL, sent)? else {
        return Err(Error::Bug(format!("{partner} has no {code}")));
    };
    let transfer = tx.link(moves::MODEL, sent, "transfer_id")?.unwrap_or(0);
    let date = ago(tx, days)?;
    let back = returns::create_for(tx, transfer, &[(sent, Dec::from_int(quantity)?)], date)?;
    complete::complete(tx, back, date)
}

/// Where goods lie that a customer has brought back: not on a shelf yet.
fn just_back(tx: &mut Tx, code: &str) -> Res<i64> {
    let company = tx.xid("base.company")?;
    let own = warehouse::of_company(tx, company)?;
    let here = field("product_id")
        .eq(demo::product(tx, code)?)
        .and(field("location_id").eq(warehouse::stock(tx, own)?));
    let found = tx.find(quant::MODEL, here)?;
    found.ok_or_else(|| Error::Bug(format!("no {code} has come back")))
}
