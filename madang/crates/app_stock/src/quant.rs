//! What lies where: one row for each product, place and lot. Only this crate writes it, together with the lines that
//! explain it, and never as the user. A row without goods and reservations goes.

use crate::{MANAGER, USER, location, lot};
use app_base::product;
use mbase::{Date, Dec, Res};
use mkernel::*;

pub const MODEL: &str = "stock.quant";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "재고")
        .field("product_id", many2one("상품", product::MODEL).required())
        .field("location_id", many2one("위치", location::MODEL).required())
        .field(
            "lot_id",
            many2one("로트·일련번호", lot::MODEL).on_delete_restrict(),
        )
        .field("quantity", decimal("보유"))
        .field("reserved", decimal("예약"))
        .field(
            "free",
            decimal("가용")
                .compute(free, &["quantity", "reserved"])
                .stored(),
        )
        .field(
            "since",
            date("들어온 날")
                .required()
                .default(today())
                .help("먼저 들어온 것부터 내보냅니다."),
        )
        .field("unit_id", related("단위", "product_id.unit_id"))
        .field(
            "category_id",
            related("분류", "product_id.category_id").stored(),
        )
        .field(
            "company_id",
            related("회사", "location_id.company_id").stored(),
        )
        .field(
            "warehouse_id",
            related("창고", "location_id.warehouse_id").stored(),
        )
        .field("label", related("이름", "product_id.label").stored())
        .title("label")
        .search_by(&["product_id.label", "product_id.barcode", "lot_id.name"])
        .order("product_id, location_id, since, id")
        .unique(
            &["product_id", "location_id", "lot_id"],
            "같은 재고가 두 줄이 되었습니다.",
        )
        .permit(USER, "r", Domain::All)
        .permit(MANAGER, "r", Domain::All)
        .restrict("r", in_my_companies())
        .done()?;
    lot::extend(b)
}

/// Goods of one product at one place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Place {
    pub product: i64,
    pub location: i64,
    pub lot: Option<i64>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Row {
    pub place: Place,
    pub quantity: Dec,
    pub reserved: Dec,
}

impl Row {
    pub(crate) fn free(&self) -> Res<Dec> {
        self.quantity.sub(self.reserved)
    }
}

pub(crate) fn row_at(tx: &mut Tx, place: Place) -> Res<Row> {
    let (quantity, reserved) = match find(tx, place)? {
        Some(id) => (
            tx.dec(MODEL, id, "quantity")?,
            tx.dec(MODEL, id, "reserved")?,
        ),
        None => (Dec::ZERO, Dec::ZERO),
    };
    Ok(Row {
        place,
        quantity,
        reserved,
    })
}

/// The rows at this place and below it, those that came first at the front.
pub(crate) fn rows_under(tx: &mut Tx, product: i64, location: i64) -> Res<Vec<Row>> {
    let here = field("product_id")
        .eq(product)
        .and(field("location_id").child_of(location));
    let mut rows = Vec::new();
    for id in tx.page(MODEL, &Query::new(here).order("since, id"))? {
        let Some(location) = tx.link(MODEL, id, "location_id")? else {
            continue;
        };
        rows.push(Row {
            place: Place {
                product,
                location,
                lot: tx.link(MODEL, id, "lot_id")?,
            },
            quantity: tx.dec(MODEL, id, "quantity")?,
            reserved: tx.dec(MODEL, id, "reserved")?,
        });
    }
    Ok(rows)
}

/// Goods arrive or, with a negative quantity, leave.
pub(crate) fn shift(tx: &mut Tx, place: Place, quantity: Dec, date: Date) -> Res<()> {
    change(tx, place, quantity, Dec::ZERO, date)
}

/// Sets goods aside or, with a negative quantity, frees them.
pub(crate) fn reserve(tx: &mut Tx, place: Place, quantity: Dec) -> Res<()> {
    let today = tx.today();
    change(tx, place, Dec::ZERO, quantity, today)
}

fn change(tx: &mut Tx, place: Place, quantity: Dec, reserved: Dec, date: Date) -> Res<()> {
    let Some(id) = find(tx, place)? else {
        if quantity.is_zero() && reserved.is_zero() {
            return Ok(());
        }
        let vals = vals! {
            "product_id" => place.product,
            "location_id" => place.location,
            "lot_id" => place.lot,
            "quantity" => quantity,
            "reserved" => reserved,
            "since" => date,
        };
        tx.create(MODEL, vals)?;
        return Ok(());
    };
    let on_hand = tx.dec(MODEL, id, "quantity")?;
    let new = on_hand.add(quantity)?;
    let set_aside = tx.dec(MODEL, id, "reserved")?.add(reserved)?;
    if new.is_zero() && set_aside.is_zero() {
        return tx.delete(MODEL, &[id]);
    }
    let mut vals = vals! { "quantity" => new, "reserved" => set_aside };
    if !on_hand.is_positive() && new.is_positive() {
        vals.put("since", date);
    }
    tx.write(MODEL, &[id], vals)
}

fn find(tx: &mut Tx, place: Place) -> Res<Option<i64>> {
    let lot = match place.lot {
        Some(lot) => field("lot_id").eq(lot),
        None => field("lot_id").is_empty(),
    };
    let here = field("product_id")
        .eq(place.product)
        .and(field("location_id").eq(place.location))
        .and(lot);
    tx.find(MODEL, here)
}

fn free(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let quantity = tx.dec(MODEL, *id, "quantity")?;
        let free = quantity.sub(tx.dec(MODEL, *id, "reserved")?)?;
        tx.assign(MODEL, *id, "free", free)?;
    }
    Ok(())
}
