use crate::{bill, check, delivery, order, screens};
use app_base::demo::{partner, product};
use mbase::Res;
use mkernel::*;
use mui::Module;

const TRADE: Module = Module {
    models: trade,
    screens: screens::screens,
    admin: mui::no_screens,
};
const CHECK: Module = Module {
    models: check::register,
    screens: check::screens,
    admin: mui::no_screens,
};

pub const ALL: &[Module] = &[app_base::MODULE, TRADE, CHECK, mpackage::manage::MODULE];

fn trade(b: &mut Builder) -> Res<()> {
    order::register(b)?;
    delivery::register(b)?;
    bill::register(b)?;
    b.seed(seed);
    Ok(())
}

fn seed(tx: &mut Tx) -> Res<()> {
    tx.seed(
        "trade.vat",
        order::TAXES,
        vals! { "name" => "부가세 10%", "percent" => 10 },
    )?;
    tx.seed(
        "trade.free",
        order::TAXES,
        vals! { "name" => "면세", "percent" => 0 },
    )?;
    tx.seed_once("trade.admin", |tx| {
        app_base::user::give_admin(tx, &[order::CLERK])
    })
}

pub fn load_demo(tx: &mut Tx) -> Res<()> {
    app_base::demo::load(tx)?;
    let today = tx.today();
    for (partner_code, days, lines) in [
        ("DC01", 3, vec![("PAP-A4-75", 10), ("PEN-WB", 24)]),
        ("DC02", -1, vec![("DEV-LM", 1), ("PCK-LBL", 5)]),
        ("DC05", 12, vec![("PEN-HB", 100)]),
    ] {
        let mut items = Vec::new();
        for (code, quantity) in lines {
            let product = product(tx, code)?;
            items.push(Cmd::Create(
                vals! { "product_id" => product, "quantity" => quantity },
            ));
        }
        let due = today.add_days(days)?;
        let vals = vals! {
            "partner_id" => partner(tx, partner_code)?,
            "date" => today.add_days(-5)?,
            "due" => due,
            "line_ids" => items,
        };
        let id = tx.create(order::MODEL, vals)?;
        if days < 10 {
            tx.run_action(order::MODEL, "confirm", &[id], &vals! {})?;
        }
    }
    Ok(())
}
