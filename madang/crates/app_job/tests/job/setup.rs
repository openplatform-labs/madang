pub use crate::shared::*;
use app_job::cost::{COSTS, figures};
use app_job::{OF, site};
use app_purchase::bill::{What, create};
use app_stock::plan::{Plan, Want};
use app_stock::{check, complete, transfer};
use mbase::{Clock, DateTime, Dec, Error, Res};
use mkernel::*;
use mui::Module;

pub const JOB: &str = app_job::job::MODEL;
pub const ELEMENT: &str = app_job::element::MODEL;
pub const COST: &str = app_job::cost::MODEL;
pub const STOCK_MOVE: &str = "stock.move";
pub const TODAY: &str = "2026-12-24";

pub const MODULES: [Module; 9] = [
    app_base::MODULE,
    app_hr::MODULE,
    app_crm::MODULE,
    app_stock::MODULE,
    app_account::MODULE,
    app_sale::MODULE,
    app_purchase::MODULE,
    app_valuation::MODULE,
    app_job::MODULE,
];

pub fn db() -> Res<Db> {
    let registry = mui::declare_models(&MODULES, |_: &mut Builder| Ok(()))?;
    Db::for_tests(registry, Clock::fixed(DateTime::from_secs(1_798_070_400)?))
}

pub fn step<T>(db: &mut Db, work: impl FnOnce(&mut Tx) -> Res<T>) -> Res<T> {
    db.run(&Ctx::system(), work)
}

/// The end of every case: nothing is broken, and the elements have what the books have.
pub fn close(mut db: Db) -> Res<()> {
    step(&mut db, agrees)?;
    db.audit()
}

pub fn agrees(tx: &mut Tx) -> Res<()> {
    check::invariants(tx)?;
    let mut sum = Dec::ZERO;
    let leaves = Query::new(field("is_leaf").eq(true)).archived();
    for id in tx.page(ELEMENT, &leaves)? {
        sum = sum.add(figures(tx, id)?.spent)?;
    }
    let own = field(OF)
        .is_set()
        .and(field("state").eq("posted"))
        .and(field("account_type").is_in(COSTS));
    let own = tx.search(ITEM, own)?;
    assert_eq!(tx.sum(ITEM, &own, "balance")?, sum);
    // The rows for whole projects say the same.
    let mut totals = Dec::ZERO;
    for id in tx.search(COST, field("is_total").eq(true))? {
        totals = totals.add(tx.dec(COST, id, "spent")?)?;
    }
    assert_eq!(totals, sum);
    Ok(())
}

/// A project with one element, and a vendor.
pub fn setup(tx: &mut Tx) -> Res<(i64, i64)> {
    let job = job(tx, "설비 납품")?;
    Ok((part(tx, job, "작업")?, vendor(tx, "가온지업")?))
}

pub fn job(tx: &mut Tx, name: &str) -> Res<i64> {
    let login = name.replace(' ', "");
    let root = tx.create(
        "res.users",
        vals! { "name" => name, "login" => login, "password" => "x" },
    )?;
    tx.create(JOB, vals! { "name" => name, "user_id" => root })
}

pub fn part(tx: &mut Tx, job: i64, name: &str) -> Res<i64> {
    tx.create(ELEMENT, vals! { "name" => name, "job_id" => job })
}

pub fn beside(tx: &mut Tx, element: i64) -> Res<i64> {
    let job = tx.link(ELEMENT, element, "job_id")?.unwrap();
    part(tx, job, "다른 작업")
}

pub fn service(tx: &mut Tx, name: &str) -> Res<i64> {
    let vals = vals! { "name" => name, "type" => "service" };
    tx.create("product.product", vals)
}

pub fn draft_order(tx: &mut Tx, shop: i64, element: i64, goods: &[(i64, &str, &str)]) -> Res<i64> {
    let order = order(tx, shop, goods)?;
    for line in lines(tx, order)? {
        tx.set(LINE, line, OF, element)?;
    }
    Ok(order)
}

pub fn buy(tx: &mut Tx, shop: i64, element: i64, goods: &[(i64, &str, &str)]) -> Res<i64> {
    let order = draft_order(tx, shop, element, goods)?;
    assert!(confirm(tx, order)?);
    Ok(order)
}

/// A draft for so much of the first item, without the others.
pub fn draft(tx: &mut Tx, order: i64, quantity: &str, date: &str) -> Res<i64> {
    let bill = create(tx, &[order], What::Owed, Some(day(date)), "")?[0];
    let items = tx.links(MOVE, bill, "item_ids")?;
    tx.set(ITEM, items[0], "quantity", dec(quantity))?;
    tx.delete(ITEM, &items[1..])?;
    Ok(bill)
}

pub fn plan_to_site(tx: &mut Tx, element: Option<i64>, product: i64, quantity: &str) -> Res<i64> {
    let plan = Plan {
        kind: transfer::Kind::Out,
        warehouse: tx.find("stock.warehouse", Domain::All)?.unwrap(),
        partner: None,
        date: tx.today(),
        origin: "J-1".to_string(),
        set: vals! { "target_id" => site::place(tx)? },
        wants: vec![Want {
            product,
            quantity: dec(quantity),
            unit: tx.link("product.product", product, "unit_id")?.unwrap(),
            set: vals! { OF => element },
        }],
    };
    app_stock::plan::create(tx, &plan)?.ok_or_else(|| Error::Bug("nothing planned".to_string()))
}

pub fn finish(tx: &mut Tx, transfer: i64) -> Res<()> {
    let today = tx.today();
    complete::complete(tx, transfer, today)?;
    Ok(())
}

pub fn to_site(tx: &mut Tx, element: i64, product: i64, quantity: &str) -> Res<i64> {
    let made = plan_to_site(tx, Some(element), product, quantity)?;
    finish(tx, made)?;
    Ok(made)
}

/// Promised, kept, spent, as the function and the row of the element say it.
pub fn told(tx: &mut Tx, element: i64) -> Res<[String; 3]> {
    let found = figures(tx, element)?;
    let found = [found.promised, found.kept, found.spent].map(|one| one.to_string());
    let row = tx.find(COST, field("element_id").eq(element))?.unwrap();
    let mut shown = Vec::new();
    for name in ["promised", "kept", "spent"] {
        shown.push(tx.dec(COST, row, name)?.to_string());
    }
    assert_eq!(shown, found);
    Ok(found)
}

/// A draft entry of 70,000 on an account for costs, for this element.
pub fn by_hand(tx: &mut Tx, element: i64) -> Res<i64> {
    let account = |tx: &mut Tx, kind: &str| {
        let found = tx.find("account.account", field("type").eq(kind))?;
        found.ok_or_else(|| Error::Bug(format!("no {kind}")))
    };
    let (cost, cash) = (account(tx, "expense")?, account(tx, "current_liability")?);
    let journal = tx.find("account.journal", field("type").eq("general"))?;
    let lines = vec![
        Cmd::Create(
            vals! { "account_id" => cost, "debit" => 70_000, "name" => "출장", OF => element },
        ),
        Cmd::Create(vals! { "account_id" => cash, "credit" => 70_000, "name" => "출장" }),
    ];
    let vals = vals! { "date" => day(TODAY), "journal_id" => journal, "line_ids" => lines };
    tx.create(MOVE, vals)
}

pub const BUDGET: &str = app_job::budget::MODEL;
pub const SHARE: &str = app_job::budget::LINE;
pub const OVERRUN: &str = app_job::overrun::MODEL;

/// A budget of these amounts, not asked about yet.
pub fn budget(tx: &mut Tx, reason: &str, amounts: &[(i64, &str)]) -> Res<i64> {
    let job = tx.link(ELEMENT, amounts[0].0, "job_id")?;
    let lines: Vec<Cmd> = amounts
        .iter()
        .map(|(element, amount)| {
            Cmd::Create(vals! { "element_id" => *element, "amount" => dec(amount) })
        })
        .collect();
    let vals = vals! { "job_id" => job, "reason" => reason, "line_ids" => lines };
    tx.create(BUDGET, vals)
}

/// The same, asked about and approved.
pub fn approved(tx: &mut Tx, reason: &str, amounts: &[(i64, &str)]) -> Res<i64> {
    let made = budget(tx, reason, amounts)?;
    app_job::budget::ask(tx, made)?;
    app_job::budget::approve(tx, made)?;
    Ok(made)
}

/// What the company does about an order over the budget.
pub fn rule(tx: &mut Tx, rule: &str) -> Res<()> {
    let company = tx.company().unwrap();
    tx.set("res.company", company, app_job::control::RULE, rule)
}

/// Budget, what is left of it, and whether it is exceeded, as the row of the element says it.
pub fn left(tx: &mut Tx, element: i64) -> Res<(String, String, bool)> {
    let row = tx.find(COST, field("element_id").eq(element))?.unwrap();
    Ok((
        tx.dec(COST, row, "budget")?.to_string(),
        tx.dec(COST, row, "left")?.to_string(),
        tx.flag(COST, row, "is_over")?,
    ))
}
