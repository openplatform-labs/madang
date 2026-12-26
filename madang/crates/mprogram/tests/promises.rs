//! What `PROMISES.md` says is there. A module from outside builds on these names, so none may go or change its kind.

use app_base::demo::{partner, product};
use app_sale::{check, order};
use mbase::{Error, Res};
use mkernel::*;
use mprogram::standard;
use mui::testing::{open, user};
use mui::{Module, Screens};

const TEXT: &str = include_str!("PROMISES.md");

/// The lines of the list.
fn lines() -> Vec<&'static str> {
    let list = TEXT.split("```").nth(1).unwrap_or("");
    list.lines().filter(|line| !line.is_empty()).collect()
}

/// Of each line that begins with `what`: the next word, and the rest.
fn promised(what: &str) -> Vec<(&'static str, &'static str)> {
    let mut found = Vec::new();
    for line in lines() {
        if let Some((first, rest)) = line.split_once(' ')
            && first == what
        {
            found.push(rest.split_once(' ').unwrap_or((rest, "")));
        }
    }
    found
}

fn kind_of(kind: &Kind) -> String {
    match kind {
        Kind::Id | Kind::Int => "int".to_string(),
        Kind::Bool => "bool".to_string(),
        Kind::Dec { .. } | Kind::Money { .. } => "dec".to_string(),
        Kind::Text | Kind::LongText | Kind::Choice(_) => "text".to_string(),
        Kind::Date => "date".to_string(),
        Kind::DateTime => "datetime".to_string(),
        Kind::One { to } => format!("one {to}"),
        Kind::Many { to, .. } | Kind::Links { to } => format!("many {to}"),
        Kind::Related { path } => format!("related {path}"),
    }
}

fn nothing(_: &mut Builder) -> Res<()> {
    Ok(())
}

/// Takes hold of each promised part of a form, which fails at the start if there is none.
fn hold(s: &mut Screens) {
    for (model, section) in promised("section") {
        s.change_form(model, |form| form.change_section(section, |it| it));
    }
}

#[test]
fn the_list_can_be_read() {
    let known = ["field", "action", "section", "group"];
    for line in lines() {
        assert!(known.iter().any(|it| line.starts_with(it)), "{line}");
    }
    for what in known {
        assert!(!promised(what).is_empty(), "{what}");
    }
}

#[test]
fn every_promised_name_is_there() -> Res<()> {
    let mut modules = standard::MODULES.to_vec();
    modules.push(Module {
        models: nothing,
        screens: hold,
        admin: mui::no_screens,
    });
    let app = open(&modules)?;
    app.run(&Ctx::system(), |tx| {
        for (path, kind) in promised("field") {
            let (model, name) = path.rsplit_once('.').unwrap_or_default();
            let field = tx.registry().field(model, name)?;
            assert_eq!(kind_of(&field.kind), kind, "{path}");
        }
        for (model, action) in promised("action") {
            let found = tx.registry().model(model)?.action(action);
            assert!(found.is_some(), "{model} {action}");
        }
        for (code, _) in promised("group") {
            let found = tx.count("res.groups", field("code").eq(code))?;
            assert_eq!(found, 1, "{code}");
        }
        Ok(())
    })
}

fn refuse(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(order::MODEL, *id, "state")? == "confirmed" {
            let total = tx.dec(order::MODEL, *id, "total")?;
            let currency = tx.link(order::MODEL, *id, "currency_id")?.is_some();
            let customer = tx.link(order::MODEL, *id, "commercial_id")?.is_some();
            assert!(total.is_positive() && currency && customer);
            return Err(Error::Invalid(format!("no: {total}")));
        }
    }
    Ok(())
}

fn guard(b: &mut Builder) -> Res<()> {
    b.extend(order::MODEL).on_change(&["state"], refuse).done()
}

/// The button and the function both pass `on_change`, and what it refuses has not happened.
#[test]
fn whoever_confirms_passes_the_same_place() -> Res<()> {
    let mut modules = standard::MODULES.to_vec();
    modules.push(Module {
        models: guard,
        screens: mui::no_screens,
        admin: mui::no_screens,
    });
    let app = open(&modules)?;
    app.run(&Ctx::system(), app_base::demo::load)?;
    let clerk = Ctx::user(user(&app, "clerk", &["sales.all"])?);
    let id = app.run(&clerk, |tx| {
        let (customer, pen) = (partner(tx, "DC01")?, product(tx, "PEN-HB")?);
        let line = vals! { "product_id" => pen, "quantity" => 3 };
        let vals = vals! { "partner_id" => customer, "line_ids" => vec![Cmd::Create(line)] };
        let id = tx.create(order::MODEL, vals)?;
        order::send(tx, id)?;
        Ok(id)
    })?;
    let before = app.run(&Ctx::system(), |tx| tx.dump())?;
    let direct = app.run(&clerk, |tx| order::confirm(tx, id));
    assert!(matches!(direct, Err(Error::Invalid(why)) if why.starts_with("no:")));
    let button = app.run(&clerk, |tx| {
        tx.run_action(order::MODEL, "confirm", &[id], &vals! {})
    });
    assert!(matches!(button, Err(Error::Invalid(why)) if why.starts_with("no:")));
    app.run(&Ctx::system(), |tx| {
        assert_eq!(tx.dump()?, before);
        assert_eq!(tx.count("stock.transfer", field("sale_id").eq(id))?, 0);
        order::cancel(tx, id)?;
        order::reset(tx, id)?;
        assert_eq!(tx.text(order::MODEL, id, "state")?, "draft");
        check::invariants(tx)
    })
}

/// A second company with its own seller. A test from outside needs nothing more for it.
#[test]
fn another_company_sells_for_itself() -> Res<()> {
    let app = open(standard::MODULES)?;
    app.run(&Ctx::system(), app_base::demo::load)?;
    let here = Ctx::user(user(&app, "here", &["sales.manager"])?);
    let seller = user(&app, "there", &["sales.manager"])?;
    app.run(&Ctx::system(), |tx| {
        let home = tx.search("res.company", Domain::All)?;
        let home = home.first().copied().unwrap_or(0);
        let won = tx.get("res.company", home, "currency_id")?;
        let shop = tx.create(
            "res.company",
            vals! { "name" => "을", "currency_id" => won },
        )?;
        let there = vals! { "company_ids" => vec![shop], "company_id" => shop };
        tx.write("res.users", &[seller], there)
    })?;
    let there = Ctx::user(seller);
    let id = app.run(&there, |tx| {
        let (customer, pen) = (partner(tx, "DC01")?, product(tx, "PEN-HB")?);
        let line = vals! { "product_id" => pen, "quantity" => 3, "unit_price" => 500 };
        let vals = vals! { "partner_id" => customer, "line_ids" => vec![Cmd::Create(line)] };
        tx.create(order::MODEL, vals)
    })?;
    assert!(app.run(&here, |tx| order::confirm(tx, id)).is_err());
    app.run(&there, |tx| order::confirm(tx, id))?;
    app.run(&Ctx::system(), |tx| {
        assert_eq!(tx.text(order::MODEL, id, "company_id.name")?, "을");
        assert_eq!(tx.text(order::MODEL, id, "state")?, "confirmed");
        assert_eq!(tx.count("stock.transfer", field("sale_id").eq(id))?, 1);
        check::invariants(tx)
    })
}

#[test]
fn an_order_follows_its_customer_to_another_company() -> Res<()> {
    let app = open(standard::MODULES)?;
    app.run(&Ctx::system(), app_base::demo::load)?;
    let clerk = Ctx::user(user(&app, "clerk", &["sales.manager"])?);
    app.run(&clerk, |tx| {
        let (old, new) = (partner(tx, "DC01")?, partner(tx, "DC03")?);
        let vals = vals! { "name" => "한모의", "parent_id" => old };
        let person = tx.create("res.partner", vals)?;
        let id = tx.create(order::MODEL, vals! { "partner_id" => person })?;
        assert_eq!(tx.link(order::MODEL, id, "commercial_id")?, Some(old));
        tx.set("res.partner", person, "parent_id", new)?;
        assert_eq!(tx.link(order::MODEL, id, "partner_id")?, Some(person));
        assert_eq!(tx.link(order::MODEL, id, "commercial_id")?, Some(new));
        Ok(())
    })
}
