//! Transfers that other modules plan, such as for an order. They say what they want and which fields of the lines name
//! their own document, and never have to look after transfers themselves.

use crate::transfer::{self, Kind};
use crate::{moves, must, reserve, state, steps};
use app_base::{product, unit};
use mbase::{Date, Dec, Error, Res, Round};
use mkernel::*;

/// Some of one product.
#[derive(Debug, Clone)]
pub struct Want {
    pub product: i64,
    pub quantity: Dec,
    pub unit: i64,
    /// Further fields of the line, such as `sale_line_id`, `purchase_line_id` or `unit_cost`.
    pub set: Vals,
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub kind: Kind,
    pub warehouse: i64,
    pub partner: Option<i64>,
    pub date: Date,
    /// The number of the document that wants this.
    pub origin: String,
    /// Further fields of the transfer.
    pub set: Vals,
    pub wants: Vec<Want>,
}

/// Plans a transfer and confirms it. Services are left out; without any goods there is no transfer.
pub fn create(tx: &mut Tx, plan: &Plan) -> Res<Option<i64>> {
    crate::work(tx, |tx| {
        let mut transfer = None;
        for want in &plan.wants {
            if !want.quantity.is_positive() || !is_goods(tx, want.product)? {
                continue;
            }
            let own = match transfer {
                Some(own) => own,
                None => new_transfer(tx, plan)?,
            };
            transfer = Some(own);
            add(tx, own, want, want.quantity, want.unit)?;
        }
        if let Some(transfer) = transfer {
            steps::confirm(tx, transfer)?;
        }
        Ok(transfer)
    })
}

/// Brings what is planned for some lines of a document to what these want in all, however often it is called. `by` is
/// the field of `stock.move` that names the line, such as `sale_line_id`, which `Want::set` has to have. What went out
/// counts, what came back lowers what must stay, and cancelled lines count for nothing. What is missing is added to
/// what is still open for the document, or else planned anew; what is too much is taken from what is open. Less than what
/// went already is refused. The result is the transfer that got something new.
pub fn cover(tx: &mut Tx, plan: &Plan, by: &str) -> Res<Option<i64>> {
    crate::work(tx, |tx| {
        let mut lines = Vec::new();
        for want in &plan.wants {
            lines.push(want.set.link(by).map_err(|_| {
                Error::Bug(format!(
                    "Want::set has no {by}, which tells the lines apart"
                ))
            })?);
        }
        let mut changed = Vec::new();
        let mut missing = Vec::new();
        for (want, line) in plan.wants.iter().zip(&lines) {
            if !is_goods(tx, want.product)? {
                continue;
            }
            let more = lower(tx, want, by, *line, &mut changed)?;
            if more.is_positive() {
                missing.push((want, *line, more));
            }
        }
        let mut target = None;
        for (want, line, more) in missing {
            if raise(tx, plan, want, by, line, more, &mut changed)? {
                continue;
            }
            let own = match target {
                Some(own) => own,
                None => match open_transfer(tx, plan, by, &lines)? {
                    Some(open) => open,
                    None => new_transfer(tx, plan)?,
                },
            };
            target = Some(own);
            add_missing(tx, own, want, more)?;
        }
        reserve::settle_for(tx, &changed)?;
        if let Some(target) = target {
            join(tx, target)?;
        }
        Ok(target)
    })
}

/// Cancels what is still open for these lines of a document. What went already stays.
pub fn cancel_open(tx: &mut Tx, by: &str, lines: &[i64]) -> Res<()> {
    crate::work(tx, |tx| {
        let open = field(by)
            .is_in(lines.to_vec())
            .and(field("state").is_in(state::UNFINISHED));
        let open = tx.search(moves::MODEL, open)?;
        steps::cancel_moves(tx, &open)
    })
}

/// What was done for one line of a document, in the unit in which the product is counted: what went and stayed.
pub fn done_for(tx: &mut Tx, by: &str, line: i64) -> Res<Dec> {
    tx.sudo(|tx| {
        let all = tx.search(moves::MODEL, field(by).eq(line))?;
        let trips = Trips::of(tx, &all)?;
        trips.sent.sub(trips.back)
    })
}

/// How far the goods for one line of a document have got, in the unit in which the product is counted. A computed
/// field that uses it depends on `state`, `done`, `needed` and `return_of_id` of the moves.
#[derive(Debug, Clone, Default)]
pub struct Trips {
    /// What went for the first time.
    pub sent: Dec,
    /// What of it came back and stayed.
    pub back: Dec,
    /// What is planned to go for the first time.
    pub planned: Dec,
    /// What came back and is planned to go once more.
    pub again: Dec,
    /// The open lines for `planned` and for `again`.
    open: Vec<i64>,
    open_again: Vec<i64>,
}

impl Trips {
    /// `moves` are all lines for the line of the document, also those of returns.
    pub fn of(tx: &mut Tx, moves: &[i64]) -> Res<Trips> {
        let mut trips = Trips::default();
        for id in moves {
            let turns = turns(tx, *id)?;
            let is_back = turns % 2 == 1;
            match tx.text(moves::MODEL, *id, "state")?.as_str() {
                "cancelled" => {}
                "done" => {
                    let done = tx.dec(moves::MODEL, *id, "done")?;
                    if turns == 0 {
                        trips.sent = trips.sent.add(done)?;
                    } else if is_back {
                        trips.back = trips.back.add(done)?;
                    } else {
                        trips.back = trips.back.sub(done)?;
                    }
                }
                _ if is_back => {}
                _ => {
                    let needed = tx.dec(moves::MODEL, *id, "needed")?;
                    if turns == 0 {
                        trips.planned = trips.planned.add(needed)?;
                        trips.open.push(*id);
                    } else {
                        trips.again = trips.again.add(needed)?;
                        trips.open_again.push(*id);
                    }
                }
            }
        }
        Ok(trips)
    }
}

/// How often goods have turned around: a return has once, the return of that return twice.
fn turns(tx: &mut Tx, id: i64) -> Res<usize> {
    let (mut own, mut turns) = (id, 0usize);
    while let Some(before) = tx.link(moves::MODEL, own, "return_of_id")? {
        own = before;
        turns = turns.saturating_add(1);
    }
    Ok(turns)
}

/// Takes from the open lines what is too much, or says how much is missing.
fn lower(tx: &mut Tx, want: &Want, by: &str, line: i64, changed: &mut Vec<i64>) -> Res<Dec> {
    let own_unit = must(tx.link(product::MODEL, want.product, "unit_id")?, "단위")?;
    let wanted = unit::convert(tx, want.quantity, want.unit, own_unit, Round::HalfUp)?;
    let all = tx.search(moves::MODEL, field(by).eq(line))?;
    let trips = Trips::of(tx, &all)?;
    let kept = trips.sent.sub(trips.back)?;
    if wanted < kept {
        let name = tx.text(product::MODEL, want.product, "full_name")?;
        let kept = kept.shown();
        return Err(crate::refuse(&format!(
            "'{name}'은(는) 이미 {kept}을(를) 처리해서 그보다 적게 할 수 없습니다. 먼저 반품하십시오."
        )));
    }
    let still = wanted.sub(trips.sent)?.max(Dec::ZERO);
    let room = wanted.sub(kept)?.sub(still)?;
    take(tx, trips.open_again, trips.again.sub(room)?, changed)?;
    let over = trips.planned.sub(still)?;
    if over.is_negative() {
        return over.neg();
    }
    take(tx, trips.open, over, changed)?;
    Ok(Dec::ZERO)
}

/// Plans so much less on these open lines, the latest first.
fn take(tx: &mut Tx, open: Vec<i64>, over: Dec, changed: &mut Vec<i64>) -> Res<()> {
    let mut over = over;
    for id in open.into_iter().rev() {
        if !over.is_positive() {
            break;
        }
        let needed = tx.dec(moves::MODEL, id, "needed")?;
        if needed <= over {
            steps::cancel_moves(tx, &[id])?;
            over = over.sub(needed)?;
        } else {
            moves::put_needed(tx, id, needed.sub(over)?)?;
            changed.push(id);
            over = Dec::ZERO;
        }
    }
    Ok(())
}

/// Adds to a line that is open for the same line of the document, if there is one.
fn raise(
    tx: &mut Tx,
    plan: &Plan,
    want: &Want,
    by: &str,
    line: i64,
    more: Dec,
    changed: &mut Vec<i64>,
) -> Res<bool> {
    let open = field(by)
        .eq(line)
        .and(field("product_id").eq(want.product))
        .and(field("return_of_id").is_empty())
        .and(field("state").is_in(state::UNFINISHED))
        .and(field("transfer_id.kind").eq(plan.kind.code()))
        .and(field("transfer_id.warehouse_id").eq(plan.warehouse));
    let Some(id) = tx.find(moves::MODEL, open)? else {
        return Ok(false);
    };
    let needed = tx.dec(moves::MODEL, id, "needed")?.add(more)?;
    moves::put_needed(tx, id, needed)?;
    changed.push(id);
    Ok(true)
}

/// A transfer that is open for another line of the same document.
fn open_transfer(tx: &mut Tx, plan: &Plan, by: &str, lines: &[i64]) -> Res<Option<i64>> {
    let open = field(by)
        .is_in(lines.to_vec())
        .and(field("return_of_id").is_empty())
        .and(field("state").is_in(state::OPEN))
        .and(field("transfer_id.kind").eq(plan.kind.code()))
        .and(field("transfer_id.warehouse_id").eq(plan.warehouse))
        .and(field("transfer_id.partner_id").eq(plan.partner));
    match tx.find(moves::MODEL, open)? {
        Some(id) => tx.link(moves::MODEL, id, "transfer_id"),
        None => Ok(None),
    }
}

fn new_transfer(tx: &mut Tx, plan: &Plan) -> Res<i64> {
    let mut vals = plan.set.clone();
    vals.put("kind", plan.kind.code());
    vals.put("warehouse_id", plan.warehouse);
    vals.put("partner_id", plan.partner);
    vals.put("date", plan.date);
    vals.put("origin", plan.origin.as_str());
    transfer::create(tx, vals)
}

/// In the unit of the document if the missing quantity can be told in it.
fn add_missing(tx: &mut Tx, transfer: i64, want: &Want, more: Dec) -> Res<()> {
    let own_unit = must(tx.link(product::MODEL, want.product, "unit_id")?, "단위")?;
    let (quantity, unit) = moves::expressed(tx, more, own_unit, want.unit)?;
    add(tx, transfer, want, quantity, unit)
}

fn add(tx: &mut Tx, transfer: i64, want: &Want, quantity: Dec, unit: i64) -> Res<()> {
    let count = tx.links(transfer::MODEL, transfer, "move_ids")?.len();
    let count = i64::try_from(count).map_err(|_| Error::Overflow)?;
    let mut vals = want.set.clone();
    vals.put("transfer_id", transfer);
    vals.put("product_id", want.product);
    vals.put("quantity", quantity);
    vals.put("unit_id", unit);
    if !vals.has("sequence") {
        vals.put("sequence", count.saturating_add(1).saturating_mul(10));
    }
    tx.create(moves::MODEL, vals)?;
    Ok(())
}

/// Confirms what was added, with the transfer if it is new.
fn join(tx: &mut Tx, transfer: i64) -> Res<()> {
    if tx.text(transfer::MODEL, transfer, "state")? == "draft" {
        return steps::confirm(tx, transfer);
    }
    let new = moves::of(tx, transfer, &["draft"])?;
    steps::confirm_moves(tx, &new)
}

fn is_goods(tx: &mut Tx, product: i64) -> Res<bool> {
    Ok(tx.text(product::MODEL, product, "type")? == "goods")
}
