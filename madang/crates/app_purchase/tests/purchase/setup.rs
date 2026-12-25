pub use crate::shared::*;
use app_stock::{check, complete};
use mbase::{Clock, DateTime, Res};
use mkernel::*;

/// 2026-12-24 09:00 in Korea.
const NOW: i64 = 1_798_070_400;

pub fn empty() -> Res<Db> {
    with(|_| Ok(()))
}

/// An empty database with a module of the test on top.
pub fn with(module: fn(&mut Builder) -> Res<()>) -> Res<Db> {
    let mut builder = Builder::new();
    for known in [
        app_base::MODULE,
        app_stock::MODULE,
        app_account::MODULE,
        app_purchase::MODULE,
    ] {
        (known.models)(&mut builder)?;
    }
    module(&mut builder)?;
    Db::in_memory(builder.build()?, Clock::fixed(DateTime::from_secs(NOW)?))
}

/// Does something as the program on an empty database, and then looks whether everything still fits together.
pub fn run<T, F: FnOnce(&mut Tx) -> Res<T>>(work: F) -> Res<T> {
    let mut db = empty()?;
    let made = db.run(&Ctx::system(), work)?;
    db.run(&Ctx::system(), check::invariants)?;
    db.audit()?;
    Ok(made)
}

/// The same in two steps, since what is new may still be changed until the end of the first.
pub fn run_twice<T, F, G>(first: F, second: G) -> Res<()>
where
    F: FnOnce(&mut Tx) -> Res<T>,
    G: FnOnce(&mut Tx, T) -> Res<()>,
{
    let mut db = empty()?;
    let made = db.run(&Ctx::system(), first)?;
    db.run(&Ctx::system(), |tx| second(tx, made))?;
    db.run(&Ctx::system(), check::invariants)?;
    db.audit()
}

/// Sends so much of the first line of a receipt back.
pub fn send_back(tx: &mut Tx, transfer: i64, quantity: &str) -> Res<i64> {
    let moves = tx.links("stock.transfer", transfer, "move_ids")?;
    let back = app_stock::returns::create(tx, transfer, &[(moves[0], dec(quantity))])?;
    let today = tx.today();
    complete::complete(tx, back, today)?;
    Ok(back)
}

/// Quantity, received, still to come, billed, to be billed.
pub fn progress(tx: &mut Tx, line: i64) -> Res<[String; 5]> {
    Ok([
        tx.dec(LINE, line, "quantity")?.to_string(),
        tx.dec(LINE, line, "received")?.to_string(),
        tx.dec(LINE, line, "to_receive")?.to_string(),
        tx.dec(LINE, line, "billed")?.to_string(),
        tx.dec(LINE, line, "to_bill")?.to_string(),
    ])
}

/// State, receipt, invoice.
pub fn standing(tx: &mut Tx, order: i64) -> Res<[String; 3]> {
    Ok([
        tx.text(ORDER, order, "state")?,
        tx.text(ORDER, order, "receipt_state")?,
        tx.text(ORDER, order, "invoice_state")?,
    ])
}
