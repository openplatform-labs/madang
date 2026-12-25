use app_base::{MODULE, demo};
use mbase::{Clock, Date, DateTime, Dec, Error, Res};
use mkernel::*;
use mui::App;

/// 2026-12-24 09:00 in Korea.
const NOW: i64 = 1_798_070_400;

pub fn empty() -> Res<Db> {
    with(|b| {
        // Stands for the documents of later modules, which keep a product from being deleted.
        b.model("test.line", "주문 품목")
            .field("product_id", many2one("상품", "product.product").required())
            .done()
    })
}

/// An empty database with a module of the test on top.
pub fn with(module: fn(&mut Builder) -> Res<()>) -> Res<Db> {
    let mut builder = Builder::new();
    (MODULE.models)(&mut builder)?;
    module(&mut builder)?;
    Db::in_memory(builder.build()?, Clock::fixed(DateTime::from_secs(NOW)?))
}

/// The program with the demo.
pub fn shop() -> Res<App> {
    let app = mui::testing::open(&[MODULE])?;
    app.run(&Ctx::system(), demo::load)?;
    Ok(app)
}

pub fn find(app: &App, model: &str, domain: Domain) -> Res<i64> {
    app.run(&Ctx::system(), |tx| {
        Ok(tx.find(model, domain)?.unwrap_or(0))
    })
}

pub fn dec(text: &str) -> Res<Dec> {
    Dec::parse(text)
}

pub fn day(text: &str) -> Res<Date> {
    Date::parse(text)
}

/// The words of an error that the user gets to see.
pub fn refusal<T: std::fmt::Debug>(result: Res<T>) -> String {
    match result {
        Err(Error::Invalid(text)) => text,
        other => format!("not refused: {other:?}"),
    }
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

pub fn child(tx: &mut Tx, parent: i64, kind: &str, name: &str) -> Res<i64> {
    let vals = vals! { "parent_id" => parent, "type" => kind, "name" => name };
    tx.create("res.partner", vals)
}

pub fn product(tx: &mut Tx, name: &str, price: &str) -> Res<i64> {
    let vals = vals! { "name" => name, "list_price" => Dec::parse(price)? };
    tx.create("product.product", vals)
}

pub fn currency(tx: &mut Tx, code: &str) -> Res<i64> {
    tx.xid(&format!("base.currency/{code}"))
}

pub fn unit(tx: &mut Tx, key: &str) -> Res<i64> {
    tx.xid(&format!("base.unit/{key}"))
}

/// So many units of the currency cost this many won from this day on.
pub fn rate(tx: &mut Tx, code: &str, date: &str, value: &str) -> Res<i64> {
    let vals = vals! {
        "currency_id" => currency(tx, code)?,
        "date" => Date::parse(date)?,
        "value" => Dec::parse(value)?,
    };
    tx.create("res.currency.rate", vals)
}

/// An attribute with its values.
pub fn attribute(tx: &mut Tx, name: &str, values: &[&str]) -> Res<Vec<i64>> {
    let attribute = tx.create("product.attribute", vals! { "name" => name })?;
    let mut ids = Vec::new();
    for value in values {
        let vals = vals! { "attribute_id" => attribute, "name" => *value };
        ids.push(tx.create("product.attribute.value", vals)?);
    }
    Ok(ids)
}

/// Offers these values of an attribute for the template.
pub fn offer(tx: &mut Tx, template: i64, values: &[i64]) -> Res<Vec<i64>> {
    let mut options = Vec::new();
    for value in values {
        let vals = vals! { "template_id" => template, "value_id" => *value };
        options.push(tx.create("product.option", vals)?);
    }
    Ok(options)
}
