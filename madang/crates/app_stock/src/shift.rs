//! Moving or scrapping goods right where they lie, without planning first.

use crate::quant::{self, Place};
use crate::transfer::{self, Kind};
use crate::{complete, location, moves, must, pick, refuse, reserve, warehouse};
use app_base::product;
use mbase::{Date, Dec, Res};
use mkernel::*;
use std::collections::BTreeSet;

/// Takes some of what `stock.quant` record `quant` stands for to another place, and is done with it. The result is the
/// transfer.
pub fn shift(
    tx: &mut Tx,
    quant: i64,
    target: i64,
    quantity: Dec,
    date: Date,
    note: &str,
) -> Res<i64> {
    crate::work(tx, |tx| {
        if !quantity.is_positive() {
            return Err(refuse("'수량'은 0보다 커야 합니다."));
        }
        let source = must(tx.link(quant::MODEL, quant, "location_id")?, "위치")?;
        let product = must(tx.link(quant::MODEL, quant, "product_id")?, "상품")?;
        let own = tx.link(quant::MODEL, quant, "warehouse_id")?;
        let own = match own {
            Some(own) => own,
            None => {
                let company = tx.link(quant::MODEL, quant, "company_id")?;
                warehouse::of_company(tx, must(company, "회사")?)?
            }
        };
        let kind = if tx.text(location::MODEL, target, "kind")? == "loss" {
            Kind::Scrap
        } else {
            Kind::Internal
        };
        let there = tx.dec(quant::MODEL, quant, "quantity")?;
        if quantity > there {
            let name = tx.text(product::MODEL, product, "full_name")?;
            return Err(refuse(&format!(
                "'{name}'은(는) 이 위치에 {}만 있습니다.",
                there.shown()
            )));
        }
        let transfer = transfer::create(
            tx,
            vals! {
                "kind" => kind.code(),
                "warehouse_id" => own,
                "source_id" => source,
                "target_id" => target,
                "date" => date,
                "note" => note,
            },
        )?;
        let unit = tx.link(quant::MODEL, quant, "unit_id")?;
        let line = tx.create(
            moves::MODEL,
            vals! {
                "transfer_id" => transfer,
                "product_id" => product,
                "quantity" => quantity,
                "unit_id" => unit,
            },
        )?;
        // From here, not from what else lies below this place and may be older.
        let here = Place {
            product,
            location: source,
            lot: tx.link(quant::MODEL, quant, "lot_id")?,
        };
        complete::carry(tx, line, &pick::Goods::from([(here, quantity)]), date)?;
        complete::finish(tx, line, date)?;
        complete::end(tx, transfer, date)?;
        reserve::settle(tx, &BTreeSet::from([product]), BTreeSet::new())?;
        Ok(transfer)
    })
}

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(quant::MODEL)
        .action(
            Action::new("move", "옮기기", move_action)
                .visible_when(field("quantity").gt(Dec::ZERO))
                .groups(&[crate::USER])
                .read_only(),
        )
        .action(
            Action::new("scrap", "폐기", scrap_action)
                .visible_when(field("quantity").gt(Dec::ZERO))
                .groups(&[crate::USER])
                .read_only(),
        )
        .done()
}

fn move_action(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let quant = one(ids)?;
    if !args.has("quantity") {
        return Ok(ask("stock.move"));
    }
    let target = args.link("target_id")?;
    if !tx.may_record(location::MODEL, target, Access::Read)? {
        return Err(refuse("볼 수 없는 위치입니다."));
    }
    if tx.text(location::MODEL, target, "kind")? != "internal" {
        return Err(refuse("'옮길 위치'는 보관 위치여야 합니다."));
    }
    let today = tx.today();
    let quantity = args.dec("quantity")?;
    let transfer = shift(tx, quant, target, quantity, today, &args.text("note"))?;
    told(tx, transfer, "옮겼습니다")
}

fn scrap_action(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let quant = one(ids)?;
    if !args.has("quantity") {
        return Ok(ask("stock.scrap"));
    }
    let today = tx.today();
    let target = location::scrap(tx)?;
    let quantity = args.dec("quantity")?;
    let transfer = shift(tx, quant, target, quantity, today, &args.text("note"))?;
    told(tx, transfer, "폐기했습니다")
}

fn told(tx: &mut Tx, transfer: i64, what: &str) -> Res<Outcome> {
    let name = tx.label(transfer::MODEL, transfer)?;
    Ok(Outcome::Notice(format!("{what}. 번호는 {name}입니다.")))
}

fn one(ids: &[i64]) -> Res<i64> {
    match ids {
        [id] => Ok(*id),
        _ => Err(refuse("재고 한 줄씩 하십시오.")),
    }
}

fn ask(name: &str) -> Outcome {
    Outcome::Dialog {
        name: name.to_string(),
        args: Vals::new(),
    }
}

/// The dialogs start with all that is free.
pub(crate) fn whole(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    let mut vals = Vals::new();
    if let [id] = ids {
        let free = tx.dec(quant::MODEL, *id, "free")?;
        let all = tx.dec(quant::MODEL, *id, "quantity")?;
        vals.put("quantity", if free.is_positive() { free } else { all });
    }
    Ok(vals)
}
