pub use crate::shared::*;
use app_account::entry;
use app_sale::{billing, order as sale};
pub use app_segment::{OF, RESULT, first::MODEL as FIRST, segment::MODEL as SEGMENT};
use app_stock::{complete, plan, transfer::Kind, warehouse};
pub use mbase::{Clock, DateTime, Dec, Error, Res};
pub use mkernel::*;
use mui::{Module, ReportCell, Views};
use std::collections::BTreeMap;

pub const SETTINGS: &str = "account.settings";
pub const SALE_LINE: &str = "sale.order.line";
pub const STOCK_MOVE: &str = "stock.move";
pub const TRANSFER: &str = "stock.transfer";
pub const JOB: &str = "job.job";
pub const TODAY: &str = "2026-12-24";

pub const MODULES: [Module; 10] = [
    app_base::MODULE,
    app_hr::MODULE,
    app_crm::MODULE,
    app_stock::MODULE,
    app_account::MODULE,
    app_sale::MODULE,
    app_purchase::MODULE,
    app_valuation::MODULE,
    app_job::MODULE,
    app_segment::MODULE,
];

pub fn db() -> Res<(Db, Views)> {
    let (registry, views) = mui::declare(&MODULES)?;
    let clock = Clock::fixed(DateTime::from_secs(1_798_070_400)?);
    Ok((Db::for_tests(registry, clock)?, views.office))
}

pub fn step<T>(db: &mut Db, work: impl FnOnce(&mut Tx) -> Res<T>) -> Res<T> {
    db.run(&Ctx::system(), work)
}

pub fn segment(tx: &mut Tx, name: &str) -> Res<i64> {
    let company = tx.xid("base.company")?;
    tx.create(SEGMENT, vals! { "name" => name, "company_id" => company })
}

pub fn first(tx: &mut Tx, by: &str, what: i64, segment: i64) -> Res<i64> {
    let company = tx.xid("base.company")?;
    let name = format!("{by}_id");
    let vals = vals! { "by" => by, "company_id" => company, OF => segment };
    tx.create(FIRST, vals.set(&name, what))
}

/// From this day on, and what is of all segments.
pub fn begin(tx: &mut Tx, since: &str, common: Option<i64>) -> Res<()> {
    let company = tx.xid("base.company")?;
    let own = tx.find(SETTINGS, field("company_id").eq(company))?.unwrap();
    let vals = vals! { "segments_since" => day(since), "common_segment_id" => common };
    tx.write(SETTINGS, &[own], vals)
}

/// Machines and parts, and what is common. Goods are of the parts.
pub struct Firm {
    pub machines: i64,
    pub parts: i64,
    pub common: i64,
    pub bolt: i64,
    pub work: i64,
    pub shop: i64,
    pub customer: i64,
}

pub fn firm(tx: &mut Tx) -> Res<Firm> {
    let machines = segment(tx, "설비사업부")?;
    let parts = segment(tx, "부품사업부")?;
    let common = segment(tx, "공통")?;
    begin(tx, "2026-12-01", Some(common))?;
    let goods = tx.xid("base.category/goods")?;
    first(tx, "category", goods, parts)?;
    let services = tx.xid("base.category/service")?;
    let cost = tx.xid("account.account/5020")?;
    tx.set("product.category", services, "expense_id", cost)?;
    person(tx, "판매담당", "seller", None)?;
    let work = vals! { "name" => "제작", "type" => "service", "category_id" => services };
    Ok(Firm {
        machines,
        parts,
        common,
        bolt: product(tx, "부품", "0")?,
        work: tx.create("product.product", work)?,
        shop: vendor(tx, "가온지업")?,
        customer: vendor(tx, "가람식품")?,
    })
}

/// Somebody with an account. Their team stands below the department that has the segment.
pub fn person(tx: &mut Tx, name: &str, login: &str, own: Option<i64>) -> Res<i64> {
    let vals = vals! { "name" => name, "login" => login, "password" => "x" };
    let user = tx.create("res.users", vals)?;
    app_base::user::add_groups(tx, user, &[app_account::USER, app_crm::OWN])?;
    let place = tx.create("hr.department", vals! { "name" => format!("{name} 부서") })?;
    if let Some(own) = own {
        first(tx, "department", place, own)?;
    }
    let team = vals! { "name" => format!("{name} 팀"), "parent_id" => place };
    let team = tx.create("hr.department", team)?;
    let vals = vals! { "name" => name, "user_id" => user, "department_id" => team };
    tx.create("hr.employee", vals)?;
    Ok(user)
}

pub fn finish(tx: &mut Tx, transfer: i64) -> Res<()> {
    let today = tx.today();
    complete::complete(tx, transfer, today)?;
    Ok(())
}

/// A category with the accounts of the goods, of which nobody says a segment.
pub fn apart(tx: &mut Tx, name: &str) -> Res<i64> {
    let goods = tx.xid("base.category/goods")?;
    let mut vals = vals! { "name" => name };
    for name in [
        "stock",
        "transit",
        "cost_of_sales",
        "count_gap",
        "price_gap",
    ] {
        let name = format!("{name}_id");
        vals.put(&name, tx.get("product.category", goods, &name)?);
    }
    tx.create("product.category", vals)
}

/// By somebody without a segment, if nobody is said.
pub fn sale(tx: &mut Tx, head: Vals, line: Vals) -> Res<i64> {
    let seller = tx.find("res.users", field("login").eq("seller"))?;
    let head = if head.has("user_id") {
        head
    } else {
        head.set("user_id", seller)
    };
    let order = tx.create(sale::MODEL, head.set("line_ids", vec![Cmd::Create(line)]))?;
    sale::confirm(tx, order)?;
    Ok(order)
}

pub fn deliver(tx: &mut Tx, order: i64) -> Res<()> {
    let open = field("sale_id").eq(order).and(field("state").ne("done"));
    for open in tx.search(TRANSFER, open)? {
        finish(tx, open)?;
    }
    Ok(())
}

pub fn invoice(tx: &mut Tx, order: i64) -> Res<i64> {
    let due = billing::due(tx, order)?;
    let made = billing::create(tx, &[due])?[0];
    let today = tx.today();
    tx.set(MOVE, made, "invoice_date", today)?;
    Ok(made)
}

/// From the order to the posted invoice.
pub fn sell(tx: &mut Tx, head: Vals, line: Vals) -> Res<i64> {
    let order = sale(tx, head, line)?;
    deliver(tx, order)?;
    let made = invoice(tx, order)?;
    entry::post(tx, &[made])?;
    Ok(made)
}

pub fn bill(tx: &mut Tx, order: i64) -> Res<i64> {
    let what = app_purchase::bill::What::Owed;
    let made = app_purchase::bill::create(tx, &[order], what, Some(day(TODAY)), "")?;
    Ok(made[0])
}

/// The goods leave for the site of a project.
pub fn to_site(tx: &mut Tx, element: i64, product: i64, quantity: &str) -> Res<i64> {
    let company = tx.xid("base.company")?;
    let plan = plan::Plan {
        kind: Kind::Out,
        warehouse: warehouse::of_company(tx, company)?,
        partner: None,
        date: tx.today(),
        origin: "J-1".to_string(),
        set: vals! { "target_id" => app_job::site::place(tx)? },
        wants: vec![plan::Want {
            product,
            quantity: dec(quantity),
            unit: tx.link("product.product", product, "unit_id")?.unwrap(),
            set: vals! { app_job::OF => element },
        }],
    };
    Ok(plan::create(tx, &plan)?.unwrap())
}

/// A project of this segment, and an element of it.
pub fn project(tx: &mut Tx, own: Option<i64>, user: i64) -> Res<(i64, i64)> {
    let job = tx.create(
        JOB,
        vals! { "name" => "설비 납품", "user_id" => user, OF => own },
    )?;
    let part = tx.create("job.element", vals! { "name" => "작업", "job_id" => job })?;
    Ok((job, part))
}

/// A draft for a cost of this account, paid by the bank.
pub fn cost(tx: &mut Tx, code: &str, amount: i64, own: Option<i64>, date: &str) -> Res<i64> {
    let expense = tx.xid(&format!("account.account/{code}"))?;
    let bank = tx.xid("account.account/1020")?;
    let mut line = vals! { "account_id" => expense, "name" => "비용", "debit" => amount };
    if let Some(own) = own {
        line.put(OF, own);
    }
    let other = vals! { "account_id" => bank, "name" => "비용", "credit" => amount };
    let rows = vec![Cmd::Create(line), Cmd::Create(other)];
    tx.create(MOVE, vals! { "date" => day(date), "line_ids" => rows })
}

/// The lines of an entry that are counted.
pub fn counted(tx: &mut Tx, entry: i64) -> Res<Vec<i64>> {
    let own = field("move_id").eq(entry);
    tx.search(ITEM, own.and(field("account_type").is_in(RESULT)))
}

pub fn of(tx: &mut Tx, model: &str, id: i64) -> Res<Option<i64>> {
    tx.link(model, id, OF)
}

/// By the name of the segment, and what each type of account has in it: income above zero, costs too.
pub type Table = BTreeMap<String, [Dec; 6]>;

pub const NOTHING: &str = "지정 안 됨";

pub fn table(tx: &mut Tx, company: i64) -> Res<Table> {
    let own = field("state")
        .eq("posted")
        .and(field("company_id").eq(company))
        .and(field("account_type").is_in(RESULT));
    let mut table = Table::new();
    for id in tx.search(ITEM, own)? {
        let name = match of(tx, ITEM, id)? {
            Some(own) => tx.text(SEGMENT, own, "name")?,
            None => NOTHING.to_string(),
        };
        let kind = tx.text(ITEM, id, "account_type")?;
        let amount = tx.dec(ITEM, id, "balance")?;
        let amount = match kind.as_str() {
            "revenue" | "other_income" => amount.neg()?,
            _ => amount,
        };
        let place = RESULT.iter().position(|own| *own == kind).unwrap();
        let row = table.entry(name).or_insert([Dec::ZERO; 6]);
        row[place] = row[place].add(amount)?;
    }
    Ok(table)
}

const TITLES: [&str; 6] = [
    "매출액",
    "매출원가",
    "판매비와관리비",
    "영업외수익",
    "영업외비용",
    "법인세비용",
];

/// The segments together are what the income statement of the product says of the company.
pub fn agrees(tx: &mut Tx, views: &Views) -> Res<Table> {
    let company = tx.xid("base.company")?;
    let table = table(tx, company)?;
    let report = tx.in_company(Some(company), |tx| {
        let params = vals! {
            "since" => day("2026-12-01"), "until" => day("2026-12-31"), "compare" => "months",
        };
        (views.report("account.income")?.run)(tx, &params)
    })?;
    for (place, title) in TITLES.iter().enumerate() {
        let mut sum = Dec::ZERO;
        for row in table.values() {
            sum = sum.add(row[place])?;
        }
        let row = report
            .rows
            .iter()
            .find(|row| matches!(row.cells.first(), Some(ReportCell::Text(name)) if name == title));
        match row.and_then(|row| row.cells.get(1)) {
            Some(ReportCell::Money(amount, _)) => assert_eq!(sum, *amount, "{title}"),
            _ => assert!(sum.is_zero(), "{title}: {sum}"),
        }
    }
    Ok(table)
}

/// What a delivery took out of the stock is a cost of the segment that has the income. The result says how many lines.
pub fn goes_together(tx: &mut Tx) -> Res<usize> {
    let mut pairs = 0usize;
    for value in tx.search("stock.value", field("move_id.sale_line_id").is_set())? {
        let Some(entry) = tx.link("stock.value", value, "entry_id")? else {
            continue;
        };
        let sold = tx.link("stock.value", value, "move_id.sale_line_id.segment_id")?;
        for line in counted(tx, entry)? {
            assert_eq!(of(tx, ITEM, line)?, sold);
            pairs = pairs.saturating_add(1);
        }
    }
    let sold = field("sale_line_id")
        .is_set()
        .and(field("state").eq("posted"));
    for line in tx.search(ITEM, sold)? {
        let order = tx.link(ITEM, line, "sale_line_id.segment_id")?;
        assert_eq!(of(tx, ITEM, line)?, order);
        pairs = pairs.saturating_add(1);
    }
    Ok(pairs)
}
