use app_base::{partner, pricelist, product};
use app_commerce::{channel, desk, evidence, mark, member};
use app_stock::plan::{Plan, Want, create};
use app_stock::{complete, transfer};
use mbase::{Clock, DateTime, Dec, Error, Json, Res};
use mkernel::*;
use mui::Module;

pub const MODULES: [Module; 6] = [
    app_base::MODULE,
    app_crm::MODULE,
    app_stock::MODULE,
    app_account::MODULE,
    app_sale::MODULE,
    app_commerce::MODULE,
];

/// A word that no customer may ever read.
pub const SECRET: &str = "절대비밀";

#[derive(Clone)]
pub struct Side {
    pub member: i64,
    pub ctx: Ctx,
    pub customer: i64,
    pub person: i64,
}

/// Two customers with other prices for the same bolt.
pub struct Shop {
    pub db: Db,
    pub gap: Side,
    pub eul: Side,
    pub bolt: i64,
    pub mark: String,
    pub seller: i64,
    pub channel: i64,
    pub catalog: i64,
}

pub fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

pub fn group(tx: &mut Tx, code: &str) -> Res<i64> {
    tx.xid(&format!("group/{code}"))
}

/// A product in the catalog.
pub fn goods(tx: &mut Tx, name: &str, price: i64, catalog: Option<i64>) -> Res<i64> {
    let vals = vals! { "name" => name, "list_price" => price, "cost" => 313, "note" => SECRET };
    let id = tx.create(product::MODEL, vals)?;
    let template = tx.link(product::MODEL, id, "template_id")?.unwrap();
    let catalogs: Vec<i64> = catalog.into_iter().collect();
    tx.set(product::TEMPLATE, template, channel::CATALOGS, catalogs)?;
    Ok(id)
}

fn rule(product: i64, price: i64, from: i64) -> Cmd {
    Cmd::Create(vals! {
        "scope" => "product", "product_id" => product, "method" => "fixed",
        "price" => price, "min_quantity" => from,
    })
}

pub fn join(tx: &mut Tx, channel: i64, person: i64, email: &str) -> Res<i64> {
    let vals = vals! { "partner_id" => person, "channel_ids" => vec![channel], "email" => email };
    let id = tx.create(member::MODEL, vals)?;
    member::set_password(tx, id, "hash")?;
    Ok(id)
}

fn side(tx: &mut Tx, name: &str, rules: Vec<Cmd>, seller: i64) -> Res<(i64, i64)> {
    let vals = vals! { "name" => format!("{SECRET} {name} 가격표"), "rule_ids" => rules };
    let list = tx.create(pricelist::MODEL, vals)?;
    let company = tx.create(
        partner::MODEL,
        vals! {
            "name" => name, "type" => "company", "pricelist_id" => list, "user_id" => seller,
            "note" => SECRET, "street" => format!("{name}로 1"),
        },
    )?;
    let person = tx.create(
        partner::MODEL,
        vals! { "name" => format!("{name} 구매자"), "type" => "contact", "parent_id" => company },
    )?;
    Ok((company, person))
}

pub fn registry() -> Res<Registry> {
    let mut builder = Builder::new();
    for module in MODULES {
        (module.models)(&mut builder)?;
    }
    builder.build()
}

impl Shop {
    /// The same shop twice: with one channel, and as the second of two that have the same goods and people. What holds in
    /// the first has to hold there as well.
    pub fn each() -> Res<[Shop; 2]> {
        Ok([Shop::new()?, Shop::beside()?])
    }

    fn beside() -> Res<Shop> {
        let mut shop = Shop::new()?;
        let (here, catalog, bolt) = (shop.channel, shop.catalog, shop.bolt);
        let members = [shop.gap.member, shop.eul.member];
        shop.channel = shop.work(|tx| {
            // Nobody here should ever pay this: each has a list of their own.
            let vals = vals! {
                "name" => format!("{SECRET} 옆 가격표"), "rule_ids" => vec![rule(bolt, 777, 0)],
                "sequence" => 999,
            };
            let list = tx.create(pricelist::MODEL, vals)?;
            let vals = vals! {
                "name" => "옆 매장", "pricelist_id" => list, "catalog_ids" => vec![catalog],
            };
            let channel = tx.create(channel::MODEL, vals)?;
            let both = vals! { "channel_ids" => vec![here, channel] };
            tx.write(member::MODEL, &members, both)?;
            Ok(channel)
        })?;
        Ok(shop)
    }

    pub fn new() -> Res<Shop> {
        let now = DateTime::from_secs(1_798_070_400)?;
        let mut db = Db::for_tests(registry()?, Clock::fixed(now))?;
        db.run(&Ctx::system(), |tx| {
            let all = group(tx, app_crm::ALL)?;
            let vals = vals! { "name" => "담당", "login" => "seller", "group_ids" => vec![all] };
            let seller = tx.create("res.users", vals)?;
            let catalog = tx.create(channel::CATALOG, vals! { "name" => "모두" })?;
            let vals = vals! { "name" => "매장", "catalog_ids" => vec![catalog] };
            let channel = tx.create(channel::MODEL, vals)?;
            let bolt = goods(tx, "볼트", 1000, Some(catalog))?;
            let rules = vec![rule(bolt, 850, 0), rule(bolt, 800, 100)];
            let gap = side(tx, "갑회사", rules, seller)?;
            let eul = side(tx, "을회사", vec![rule(bolt, 900, 0)], seller)?;
            let mut enter = |(customer, person), email: &str| {
                let id = join(tx, channel, person, email)?;
                let (ctx, _) = member::entrance(tx, id, channel)?.unwrap();
                Ok::<Side, Error>(Side {
                    member: id,
                    ctx,
                    customer,
                    person,
                })
            };
            let (gap, eul) = (
                enter(gap, "gap@example.com")?,
                enter(eul, "eul@example.com")?,
            );
            let mark = mark::of(tx, product::MODEL, bolt)?;
            Ok((gap, eul, bolt, mark, seller, channel, catalog))
        })
        .map(|(gap, eul, bolt, mark, seller, channel, catalog)| Shop {
            db,
            gap,
            eul,
            bolt,
            mark,
            seller,
            channel,
            catalog,
        })
    }

    pub fn work<T, F: FnOnce(&mut Tx) -> Res<T>>(&mut self, work: F) -> Res<T> {
        self.db.run(&Ctx::system(), work)
    }

    pub fn ask(&mut self, side: &Side, path: &str, body: &str) -> Res<Json> {
        self.ask_at(side, self.channel, path, body)
    }

    pub fn ask_at(&mut self, side: &Side, channel: i64, path: &str, body: &str) -> Res<Json> {
        let body = Json::parse(body)?;
        self.db
            .run(&side.ctx, |tx| desk::answer(tx, channel, path, &body))
    }

    /// The mark of a new cart and what it comes to.
    pub fn cart(&mut self, side: &Side, mark: &str, quantity: i64) -> Res<(String, String)> {
        let body = format!(r#"{{"lines":[{{"mark":"{mark}","quantity":{quantity}}}]}}"#);
        let cart = self.ask(side, "cart", &body)?.str("cart")?.to_string();
        let total = self.ask(side, "cart/total", &format!(r#"{{"cart":"{cart}"}}"#))?;
        Ok((cart, total.str("total")?.to_string()))
    }

    pub fn order(&mut self, side: &Side, mark: &str, quantity: i64) -> Res<Json> {
        let (cart, total) = self.cart(side, mark, quantity)?;
        self.ask(side, "orders/new", &placing(&cart, 1, &total))
    }

    pub fn end(mut self) -> Res<()> {
        self.work(|tx| {
            app_stock::check::invariants(tx)?;
            app_sale::check::invariants(tx)
        })?;
        self.db.audit()
    }
}

pub fn placing(cart: &str, version: i64, total: &str) -> String {
    format!(r#"{{"cart":"{cart}","version":{version},"total":"{total}"}}"#)
}

/// Puts a catalog into a channel.
pub fn put(tx: &mut Tx, channel: i64, catalog: i64) -> Res<()> {
    tx.write(
        channel::MODEL,
        &[channel],
        vals! { "catalog_ids" => vec![Cmd::Link(catalog)] },
    )
}

/// What the program would send.
pub fn said(answer: &Res<Json>) -> String {
    match answer {
        Ok(body) => format!("200 {body}"),
        Err(Error::NotFound(text)) => format!("404 {text}"),
        Err(Error::Conflict(text)) => format!("409 {text}"),
        Err(Error::Invalid(text)) => format!("422 {text}"),
        Err(Error::Access(text)) => format!("403 {text}"),
        Err(other) => format!("503 {other}"),
    }
}

/// Puts some of it into the stock.
pub fn give(tx: &mut Tx, product: i64, quantity: &str) -> Res<()> {
    let company = tx.company().unwrap();
    let place = app_stock::warehouse::of_company(tx, company)?;
    give_at(tx, place, product, quantity)
}

pub fn give_at(tx: &mut Tx, warehouse: i64, product: i64, quantity: &str) -> Res<()> {
    let want = Want {
        product,
        quantity: dec(quantity),
        unit: tx.link(product::MODEL, product, "unit_id")?.unwrap(),
        set: vals! {},
    };
    let plan = Plan {
        kind: transfer::Kind::In,
        warehouse,
        partner: None,
        date: tx.today(),
        origin: String::new(),
        set: vals! {},
        wants: vec![want],
    };
    let made = create(tx, &plan)?.unwrap();
    let today = tx.today();
    complete::complete(tx, made, today)
}

/// From now on what two companies agree on leaves evidence. Gives the watch of the company.
#[cfg(test)]
pub fn keep_evidence(shop: &mut Shop) -> Res<i64> {
    shop.work(|tx| {
        let managers = group(tx, app_crm::MANAGER)?;
        let boss = tx.create(
            "res.users",
            vals! { "name" => "팀장", "login" => "boss", "group_ids" => vec![managers] },
        )?;
        let watch = tx.create(evidence::watch::MODEL, vals! { "person_id" => boss })?;
        tx.run_action(evidence::watch::MODEL, "start", &[watch], &Vals::new())?;
        Ok(watch)
    })
}
