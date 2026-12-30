use app_stock::transfer::Kind;
use app_stock::{check, complete, plan};
use mbase::{Clock, DateTime, Dec, Error, Res};
use mkernel::*;

/// 2026-12-24 09:00 in Korea.
const NOW: i64 = 1_798_070_400;

pub fn empty() -> Res<Db> {
    with(|b| {
        // Stands for the line of an order in a later module.
        b.model("test.line", "주문 품목")
            .field("name", text("이름"))
            .done()?;
        b.extend("stock.move")
            .field("order_line_id", many2one("주문 품목", "test.line"))
            .done()
    })
}

/// An empty database with a module of the test on top.
pub fn with(module: fn(&mut Builder) -> Res<()>) -> Res<Db> {
    let mut builder = Builder::new();
    (app_base::MODULE.models)(&mut builder)?;
    (app_stock::MODULE.models)(&mut builder)?;
    module(&mut builder)?;
    Db::for_tests(builder.build()?, Clock::fixed(DateTime::from_secs(NOW)?))
}

/// Does something as the program and then looks whether the stock still makes sense.
pub fn step<T, F: FnOnce(&mut Tx) -> Res<T>>(db: &mut Db, work: F) -> Res<T> {
    let result = db.run(&Ctx::system(), work)?;
    db.run(&Ctx::system(), check::invariants)?;
    Ok(result)
}

/// Tries something that has to fail, and gives the words that the user gets to see.
pub fn refused<T: std::fmt::Debug, F: FnOnce(&mut Tx) -> Res<T>>(
    db: &mut Db,
    work: F,
) -> Res<String> {
    let text = match db.run(&Ctx::system(), work) {
        Err(Error::Invalid(text)) => text,
        other => format!("not refused: {other:?}"),
    };
    db.run(&Ctx::system(), check::invariants)?;
    Ok(text)
}

pub fn dec(text: &str) -> Res<Dec> {
    Dec::parse(text)
}

pub fn user(tx: &mut Tx, login: &str, groups: &[&str]) -> Res<i64> {
    let mut ids = Vec::new();
    for group in groups {
        ids.push(tx.xid(&format!("group/{group}"))?);
    }
    let vals = vals! { "name" => login, "login" => login, "group_ids" => ids };
    tx.create("res.users", vals)
}

pub fn partner(tx: &mut Tx, name: &str) -> Res<i64> {
    tx.create("res.partner", vals! { "name" => name })
}

pub fn product(tx: &mut Tx, name: &str, cost: &str) -> Res<i64> {
    let vals = vals! { "name" => name, "cost" => Dec::parse(cost)? };
    tx.create("product.product", vals)
}

pub fn tracked(tx: &mut Tx, name: &str, tracking: &str) -> Res<i64> {
    let vals = vals! { "name" => name, "tracking" => tracking, "cost" => 100 };
    tx.create("product.product", vals)
}

pub fn warehouse(tx: &mut Tx) -> Res<i64> {
    let company = tx.xid("base.company")?;
    app_stock::warehouse::of_company(tx, company)
}

/// Where the goods of the first warehouse lie.
pub fn stock(tx: &mut Tx) -> Res<i64> {
    let own = warehouse(tx)?;
    app_stock::warehouse::stock(tx, own)
}

/// A confirmed transfer of the first warehouse for these quantities.
pub fn planned(tx: &mut Tx, kind: Kind, wants: &[(i64, &str)]) -> Res<i64> {
    let plan = plan_of(tx, kind, wants)?;
    let transfer = plan::create(tx, &plan)?;
    transfer.ok_or_else(|| Error::Bug("nothing to plan".to_string()))
}

pub fn plan_of(tx: &mut Tx, kind: Kind, wants: &[(i64, &str)]) -> Res<plan::Plan> {
    let mut all = Vec::new();
    for (product, quantity) in wants {
        let unit = tx.link("product.product", *product, "unit_id")?;
        all.push(plan::Want {
            product: *product,
            quantity: Dec::parse(quantity)?,
            unit: unit.unwrap_or(0),
            set: Vals::new(),
        });
    }
    Ok(plan::Plan {
        kind,
        warehouse: warehouse(tx)?,
        partner: None,
        date: tx.today(),
        origin: "시험".to_string(),
        set: Vals::new(),
        wants: all,
    })
}

/// Buys these quantities at these prices, now.
pub fn received(tx: &mut Tx, wants: &[(i64, &str, &str)]) -> Res<i64> {
    let mut plain = Vec::new();
    for (product, quantity, _) in wants {
        plain.push((*product, *quantity));
    }
    let mut plan = plan_of(tx, Kind::In, &plain)?;
    for (want, (_, _, cost)) in plan.wants.iter_mut().zip(wants) {
        want.set.put("unit_cost", Dec::parse(cost)?);
    }
    let transfer = plan::create(tx, &plan)?.unwrap_or(0);
    let today = tx.today();
    complete::complete(tx, transfer, today)?;
    Ok(transfer)
}

pub fn state(tx: &mut Tx, transfer: i64) -> Res<String> {
    tx.text("stock.transfer", transfer, "state")
}

pub fn line(tx: &mut Tx, transfer: i64) -> Res<i64> {
    let moves = tx.links("stock.transfer", transfer, "move_ids")?;
    Ok(moves.first().copied().unwrap_or(0))
}
