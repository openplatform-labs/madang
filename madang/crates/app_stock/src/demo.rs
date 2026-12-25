//! The last eight weeks in the warehouse of the invented company of `app_base::demo`, up to what waits to be done today.

mod ahead;
mod past;
mod rules;
mod shelves;

use crate::plan::{Plan, Want};
use crate::transfer::Kind;
use crate::{MANAGER, USER, warehouse};
use app_base::{demo, product, user};
use mbase::{Date, Dec, Res};
use mkernel::*;

/// Fills a new installation once, with the demo of `app_base`.
pub fn load(tx: &mut Tx) -> Res<()> {
    demo::load(tx)?;
    tx.seed_once("stock.demo", build)
}

fn build(tx: &mut Tx) -> Res<()> {
    let keeper = demo::user(tx, "stock")?;
    user::add_groups(tx, keeper, &[USER])?;
    let director = demo::user(tx, "director")?;
    user::add_groups(tx, director, &[MANAGER])?;
    shelves::build(tx)?;
    past::build(tx)?;
    ahead::build(tx)?;
    rules::build(tx)
}

/// The working day that is `days` days ago, or the Friday before it.
fn ago(tx: &Tx, days: i32) -> Res<Date> {
    let date = tx.today().add_days(days.saturating_neg())?;
    let over = i32::try_from(date.weekday().saturating_sub(5)).unwrap_or(0);
    date.add_days(over.saturating_neg())
}

/// Goods for one partner or from one: code, quantity, and what one costs if they are bought. What comes in goes to the
/// shelf for the goods of this vendor.
fn plan(
    tx: &mut Tx,
    kind: Kind,
    partner: &str,
    origin: &str,
    date: Date,
    goods: &[(&str, i64, i64)],
) -> Res<Plan> {
    let mut wants = Vec::new();
    for (code, quantity, cost) in goods {
        let product = demo::product(tx, code)?;
        let unit = crate::must(tx.link(product::MODEL, product, "unit_id")?, "단위")?;
        let set = if kind == Kind::In {
            vals! { "unit_cost" => *cost }
        } else {
            Vals::new()
        };
        wants.push(Want {
            product,
            quantity: Dec::from_int(*quantity)?,
            unit,
            set,
        });
    }
    let company = tx.xid("base.company")?;
    let mut set = Vals::new();
    if kind == Kind::In {
        let place = match partner {
            "DV03" => shelves::PACKING,
            "DV04" => shelves::MACHINES,
            _ => shelves::PAPER,
        };
        set.put("target_id", shelves::shelf(tx, place)?);
    }
    Ok(Plan {
        kind,
        warehouse: warehouse::of_company(tx, company)?,
        partner: Some(demo::partner(tx, partner)?),
        date,
        origin: origin.to_string(),
        set,
        wants,
    })
}
