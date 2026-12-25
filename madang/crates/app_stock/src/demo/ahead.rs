//! What waits for the people in the warehouse: today's deliveries, one that is late, some that lack goods, what is on
//! its way here, and counts.

use super::plan;
use super::shelves::{DOCK, MACHINES, PACKING, shelf};
use crate::count;
use crate::plan as plans;
use crate::transfer::{self, Kind};
use app_base::demo;
use mbase::{Date, Res};
use mkernel::*;

/// Days from now, kind, partner, on what ground, and goods with what one costs if they are bought.
type Trip = (
    i32,
    Kind,
    &'static str,
    &'static str,
    &'static [(&'static str, i64, i64)],
);

const TRIPS: &[Trip] = &[
    (
        -1,
        Kind::Out,
        "DC03",
        "전화 주문",
        &[("PCK-BX-S", 30, 0), ("PCK-TP-C", 5, 0)],
    ),
    (
        0,
        Kind::Out,
        "DC07",
        "전화 주문",
        &[("DEV-LM", 1, 0), ("PCK-LBL", 4, 0)],
    ),
    (
        0,
        Kind::Out,
        "DC02",
        "전화 주문",
        &[
            ("PAP-A4-75", 50, 0),
            ("PEN-GEL-BK-05", 60, 0),
            ("FIL-CLIP", 20, 0),
        ],
    ),
    (
        0,
        Kind::Out,
        "DC06",
        "방문 수령",
        &[("PAP-STK-76", 80, 0), ("PEN-ER", 30, 0)],
    ),
    (
        3,
        Kind::Out,
        "DC04",
        "추가 납품",
        &[("PCK-BX-L", 200, 0), ("PCK-TP-K", 20, 0)],
    ),
    (6, Kind::Out, "DC05", "전화 주문", &[("PAP-A3-75", 10, 0)]),
    (
        0,
        Kind::In,
        "DV03",
        "거래명세서 1302",
        &[("PCK-BX-L", 150, 745), ("PCK-BW", 10, 9300)],
    ),
    (
        2,
        Kind::In,
        "DV04",
        "Invoice PB-7804",
        &[("DEV-LM", 5, 139_200)],
    ),
    (
        5,
        Kind::In,
        "DV06",
        "Delivery note 5521",
        &[("PAP-STK-76", 100, 2680)],
    ),
];

pub(super) fn build(tx: &mut Tx) -> Res<()> {
    for (days, kind, partner, origin, goods) in TRIPS {
        let date = due(tx, *days)?;
        let plan = plan(tx, *kind, partner, origin, date, goods)?;
        plans::create(tx, &plan)?;
    }
    back_on_the_shelf(tx)?;
    counts(tx)
}

/// Written down, but nobody has looked at the printer yet.
fn back_on_the_shelf(tx: &mut Tx) -> Res<()> {
    let printer = vals! { "product_id" => demo::product(tx, "DEV-LM")?, "quantity" => 1 };
    let vals = vals! {
        "kind" => Kind::Internal.code(),
        "source_id" => shelf(tx, DOCK)?,
        "target_id" => shelf(tx, MACHINES)?,
        "note" => "점검이 끝나면 선반으로 옮깁니다.",
        "move_ids" => vec![Cmd::Create(printer)],
    };
    transfer::create(tx, vals)?;
    Ok(())
}

/// The machines are to be counted. The boxes have been, and wait for the manager.
fn counts(tx: &mut Tx) -> Res<()> {
    let machines = shelf(tx, MACHINES)?;
    count::plan(tx, machines)?;
    let keeper = demo::user(tx, "stock")?;
    let planned = tx.search(count::MODEL, field("state").eq("open"))?;
    tx.write(count::MODEL, &planned, vals! { "user_id" => keeper })?;
    let vals = vals! {
        "product_id" => demo::product(tx, "PCK-BX-M")?,
        "location_id" => shelf(tx, PACKING)?,
        "counted" => 246,
        "note" => "젖은 상자 4개 버림",
        "user_id" => keeper,
    };
    tx.create(count::MODEL, vals)?;
    Ok(())
}

/// The next working day, unless it is today.
fn due(tx: &Tx, days: i32) -> Res<Date> {
    if days < 0 {
        return super::ago(tx, days.saturating_neg());
    }
    let date = tx.today().add_days(days)?;
    match date.weekday() {
        6 if days > 0 => date.add_days(2),
        7 if days > 0 => date.add_days(1),
        _ => Ok(date),
    }
}
