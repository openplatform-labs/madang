use app_account::entry;
use app_crm::{ALL, MANAGER, OWN};
use app_sale::{billing, order};
use app_stock::complete::{self, Rest};
use app_stock::{returns, transfer};
use mbase::{Clock, Date, DateTime, Dec, Error, Res};
use mkernel::*;
use mui::testing::Browser;
use mui::{App, Module};

/// 2026-12-24 09:00 in Korea.
const NOW: i64 = 1_798_070_400;

/// Two who see their own orders, one who sees all, their manager, the warehouse and the books.
#[derive(Debug, Clone, Copy)]
pub struct People {
    pub ann: i64,
    pub ben: i64,
    pub all: i64,
    pub boss: i64,
    pub keeper: i64,
    pub clerk: i64,
}

impl People {
    fn hire(tx: &mut Tx) -> Res<People> {
        Ok(People {
            ann: user(tx, "ann", &[OWN])?,
            ben: user(tx, "ben", &[OWN])?,
            all: user(tx, "all", &[ALL])?,
            boss: user(tx, "boss", &[MANAGER])?,
            keeper: user(tx, "keeper", &[app_stock::USER])?,
            clerk: user(tx, "clerk", &[app_account::USER])?,
        })
    }
}

fn user(tx: &mut Tx, login: &str, groups: &[&str]) -> Res<i64> {
    let mut ids = Vec::new();
    for group in groups {
        ids.push(tx.xid(&format!("group/{group}"))?);
    }
    let vals = vals! { "name" => login, "login" => login, "group_ids" => ids };
    tx.create("res.users", vals)
}

pub const MODULES: [Module; 5] = [
    app_base::MODULE,
    app_crm::MODULE,
    app_stock::MODULE,
    app_account::MODULE,
    app_sale::MODULE,
];

/// An empty database so many days after `NOW`.
pub fn open(days: i64) -> Res<Db> {
    let mut builder = Builder::new();
    for module in MODULES {
        (module.models)(&mut builder)?;
    }
    let now = NOW.saturating_add(days.saturating_mul(86_400));
    let clock = Clock::fixed(DateTime::from_secs(now)?);
    Db::in_memory(builder.build()?, clock)
}

/// The program without its screens.
pub struct Shop {
    pub db: Db,
    pub people: People,
}

impl Shop {
    pub fn new() -> Res<Shop> {
        let mut db = open(0)?;
        let people = db.run(&Ctx::system(), People::hire)?;
        Ok(Shop { db, people })
    }

    /// Runs as this user, as a request does, and looks whether everything still makes sense.
    pub fn as_user<T, F: FnOnce(&mut Tx) -> Res<T>>(&mut self, user: i64, work: F) -> Res<T> {
        let result = self.db.run(&Ctx::user(user), work)?;
        self.db.run(&Ctx::system(), check)?;
        Ok(result)
    }

    pub fn system<T, F: FnOnce(&mut Tx) -> Res<T>>(&mut self, work: F) -> Res<T> {
        let result = self.db.run(&Ctx::system(), work)?;
        self.db.run(&Ctx::system(), check)?;
        Ok(result)
    }

    pub fn end(mut self) -> Res<()> {
        self.db.run(&Ctx::system(), check)?;
        self.db.audit()
    }
}

/// What the stock and the orders promise.
pub fn check(tx: &mut Tx) -> Res<()> {
    app_stock::check::invariants(tx)?;
    app_sale::check::invariants(tx)
}

/// The program with its screens.
pub struct Office {
    pub app: App,
    pub people: People,
}

impl Office {
    pub fn new() -> Res<Office> {
        let app = mui::testing::open(&MODULES)?;
        let people = app.run(&Ctx::system(), People::hire)?;
        Ok(Office { app, people })
    }

    pub fn browser(&self, user: i64) -> Res<Browser<'_>> {
        Browser::of(&self.app, user)
    }

    pub fn as_user<T, F: FnOnce(&mut Tx) -> Res<T>>(&self, user: i64, work: F) -> Res<T> {
        self.app.run(&Ctx::user(user), work)
    }

    pub fn system<T, F: FnOnce(&mut Tx) -> Res<T>>(&self, work: F) -> Res<T> {
        self.app.run(&Ctx::system(), work)
    }
}

pub fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

/// Four words as they come out of `standing`.
pub fn four(
    delivery: &str,
    invoice: &str,
    invoiced: &str,
    open: &str,
) -> (String, String, String, String) {
    let own = |text: &str| text.to_string();
    (own(delivery), own(invoice), own(invoiced), own(open))
}

pub fn day(text: &str) -> Date {
    Date::parse(text).unwrap()
}

pub fn partner(tx: &mut Tx, name: &str) -> Res<i64> {
    tx.create("res.partner", vals! { "name" => name })
}

/// Goods with this price, of which we have some.
pub fn goods(tx: &mut Tx, name: &str, price: &str, on_hand: i64) -> Res<i64> {
    let vals = vals! { "name" => name, "list_price" => dec(price), "cost" => dec(price).mul_div(dec("0.6"), Dec::ONE)? };
    let product = tx.create("product.product", vals)?;
    if on_hand > 0 {
        receive(tx, product, on_hand)?;
    }
    Ok(product)
}

pub fn service(tx: &mut Tx, name: &str, price: &str) -> Res<i64> {
    let vals = vals! { "name" => name, "type" => "service", "list_price" => dec(price) };
    tx.create("product.product", vals)
}

/// Goods that somebody sends us.
pub fn receive(tx: &mut Tx, product: i64, quantity: i64) -> Res<()> {
    use app_stock::plan::{Plan, Want, create};
    let company = tx.company().unwrap_or(0);
    let unit = tx.link("product.product", product, "unit_id")?.unwrap_or(0);
    let plan = Plan {
        kind: app_stock::transfer::Kind::In,
        warehouse: app_stock::warehouse::of_company(tx, company)?,
        partner: None,
        date: tx.today(),
        origin: String::new(),
        set: vals! {},
        wants: vec![Want {
            product,
            quantity: Dec::from_int(quantity)?,
            unit,
            set: vals! {},
        }],
    };
    let transfer = create(tx, &plan)?.unwrap_or(0);
    let today = tx.today();
    app_stock::complete::complete(tx, transfer, today)
}

/// Who a quotation belongs to: whoever writes it, and ann if the test does it itself.
pub fn seller(tx: &mut Tx) -> Res<i64> {
    let me = field("id")
        .eq(tx.uid())
        .and(field("login").is_in(["ann", "ben", "all", "boss"]));
    let known = match tx.find("res.users", me)? {
        Some(me) => Some(me),
        None => tx.find("res.users", field("login").eq("ann"))?,
    };
    Ok(known.unwrap())
}

/// A quotation with these products and quantities.
pub fn quote(tx: &mut Tx, customer: i64, goods: &[(i64, i64)]) -> Res<i64> {
    let mut lines = Vec::new();
    for (product, quantity) in goods {
        lines.push(Cmd::Create(
            vals! { "product_id" => *product, "quantity" => *quantity },
        ));
    }
    let seller = seller(tx)?;
    let vals = vals! { "partner_id" => customer, "user_id" => seller, "line_ids" => lines };
    tx.create(order::MODEL, vals)
}

/// The same, agreed.
pub fn sell(tx: &mut Tx, customer: i64, goods: &[(i64, i64)]) -> Res<i64> {
    let id = quote(tx, customer, goods)?;
    order::confirm(tx, id)?;
    Ok(id)
}

pub fn line_of(tx: &mut Tx, id: i64, place: usize) -> Res<i64> {
    Ok(tx.links(order::MODEL, id, "line_ids")?[place])
}

/// Presses a button of the order.
pub fn press(tx: &mut Tx, id: i64, action: &str) -> Res<Outcome> {
    tx.run_action(order::MODEL, action, &[id], &vals! {})
}

/// The deliveries that are still to go.
pub fn open_deliveries(tx: &mut Tx, id: i64) -> Res<Vec<i64>> {
    let open = field("sale_id")
        .eq(id)
        .and(field("state").not_in(["done", "cancelled"]))
        .and(field("return_of_id").is_empty());
    tx.search(transfer::MODEL, open)
}

/// So much of each line goes out today. The rest waits.
pub fn ship(tx: &mut Tx, id: i64, quantities: &[i64]) -> Res<()> {
    let open = open_deliveries(tx, id)?[0];
    let mut entries = complete::planned(tx, open)?;
    for (entry, quantity) in entries.iter_mut().zip(quantities) {
        entry.quantity = Dec::from_int(*quantity)?;
    }
    let today = tx.today();
    complete::complete_with(tx, open, &entries, Rest::Later, today)?;
    Ok(())
}

/// The customer brings back so much of the line.
pub fn bring_back(tx: &mut Tx, line: i64, quantity: i64) -> Res<()> {
    let gone = field("sale_line_id")
        .eq(line)
        .and(field("state").eq("done"));
    let gone = tx.search("stock.move", gone)?[0];
    let from = tx.link("stock.move", gone, "transfer_id")?.unwrap();
    let back = returns::create(tx, from, &[(gone, Dec::from_int(quantity)?)])?;
    let today = tx.today();
    complete::complete(tx, back, today)
}

/// Invoices all that is due, and posts it.
pub fn bill(tx: &mut Tx, id: i64) -> Res<i64> {
    let bill = billing::due(tx, id)?;
    let made = billing::create(tx, &[bill])?[0];
    entry::post(tx, &[made])?;
    Ok(made)
}

/// What the order says about itself: deliveries, invoices, what is invoiced and what is to be.
pub fn standing(tx: &mut Tx, id: i64) -> Res<(String, String, String, String)> {
    Ok((
        tx.text(order::MODEL, id, "delivery_state")?,
        tx.text(order::MODEL, id, "invoice_state")?,
        shown(tx, id, "invoiced_total")?,
        shown(tx, id, "to_invoice_total")?,
    ))
}

fn shown(tx: &mut Tx, id: i64, name: &str) -> Res<String> {
    Ok(tx.dec(order::MODEL, id, name)?.to_string())
}

/// The words of an error that the user gets to see.
pub fn refusal<T: std::fmt::Debug>(result: Res<T>) -> String {
    match result {
        Err(Error::Invalid(text)) => text,
        other => format!("not refused: {other:?}"),
    }
}
