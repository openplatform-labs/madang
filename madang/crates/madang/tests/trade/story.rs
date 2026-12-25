use super::{bill, check, delivery, modules, order};
use mbase::{Dec, Error, Res};
use mkernel::*;
use mui::testing::{Browser, open, user};

#[test]
fn an_order_is_checked_shipped_billed_and_paid() -> Res<()> {
    let app = open(modules::ALL)?;
    app.run(&Ctx::system(), modules::load_demo)?;
    let clerk = Ctx::user(user(&app, "clerk", &[order::CLERK])?);
    let order = app.run(&clerk, |tx| {
        let pen = app_base::demo::product(tx, "PEN-HB")?;
        let line = |quantity: i64| {
            Cmd::Create(vals! { "product_id" => pen, "quantity" => quantity, "unit_price" => 335 })
        };
        let partner = app_base::demo::partner(tx, "DC03")?;
        let vals = vals! {
            "partner_id" => partner,
            "needs_check" => true,
            "standard" => "낱개 확인",
            "line_ids" => vec![line(1), line(1), line(1)],
        };
        let order = tx.create(order::MODEL, vals)?;
        // 33.5 of tax on each line, and 100.5 on the document.
        assert_eq!(tx.dec(order::MODEL, order, "tax")?, Dec::from(101));
        assert_eq!(tx.dec(order::MODEL, order, "total")?, Dec::from(1106));
        tx.run_action(order::MODEL, "confirm", &[order], &vals! {})?;
        Ok(order)
    })?;

    let ship = |tx: &mut Tx| {
        let out = tx.links(order::MODEL, order, "delivery_ids")?;
        let args = vals! { "carrier" => "가상택배", "boxes" => 2 };
        tx.run_action(delivery::MODEL, "ship", &out, &args)
    };
    assert!(matches!(app.run(&clerk, ship), Err(Error::Invalid(text)) if text.contains("검수")));
    app.run(&clerk, |tx| {
        let checks = tx.links(order::MODEL, order, "check_ids")?;
        tx.write(check::MODEL, &checks, vals! { "result" => "pass" })?;
        ship(tx)?;
        for args in [
            vals! { "part" => "percent", "percent" => 30 },
            vals! { "part" => "rest" },
        ] {
            tx.run_action(order::MODEL, "bill", &[order], &args)?;
        }
        let bills = tx.links(order::MODEL, order, "bill_ids")?;
        let mut totals = Vec::new();
        for bill in &bills {
            totals.push(tx.dec(bill::MODEL, *bill, "total")?);
        }
        totals.sort();
        assert_eq!(totals, [Dec::from(332), Dec::from(774)]);
        tx.run_action(bill::MODEL, "pay", &bills, &vals! {})?;
        assert_eq!(tx.text(order::MODEL, order, "state")?, "done");
        Ok(())
    })
}

#[test]
fn every_screen_opens() -> Res<()> {
    let app = open(modules::ALL)?;
    app.run(&Ctx::system(), modules::load_demo)?;
    let clerk = user(&app, "clerk", &[order::CLERK])?;
    let mut browser = Browser::of(&app, clerk)?;
    for place in [
        "home",
        "list/trade.order",
        "list/trade.order?view=board",
        "list/trade.order?view=chart",
        "list/trade.delivery",
        "list/trade.bill",
        "list/trade.check",
        "report/trade.products",
        "form/trade.order/new",
        "form/trade.order/1",
        "form/trade.delivery/1",
    ] {
        browser.visit(place)?;
        assert_eq!(browser.status, 200, "{place}");
    }
    Ok(())
}
