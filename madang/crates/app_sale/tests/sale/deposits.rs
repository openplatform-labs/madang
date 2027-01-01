//! Down payments: a part of the whole order, taken off to the last won.

use crate::setup::*;
use app_account::entry;
use app_sale::{billing, deposit, line, order};
use mbase::{Dec, Res};
use mkernel::*;

fn charge(tx: &mut Tx, id: i64, percent: i64) -> Res<i64> {
    let args = vals! { "percent" => percent };
    tx.run_action(order::MODEL, "deposit", &[id], &args)?;
    let own = field("sale_order_ids").eq(id);
    let made = tx.page(entry::MODEL, &Query::new(own).order("id desc").page(0, 1))?[0];
    entry::post(tx, &[made])?;
    Ok(made)
}

/// An order over 361.36 dollars with two kinds of taxes.
fn dollars(tx: &mut Tx) -> Res<i64> {
    let dollar = tx.xid("base.currency/USD")?;
    tx.set("res.currency", dollar, "active", true)?;
    let rate = vals! { "currency_id" => dollar, "date" => tx.today(), "value" => 1400 };
    tx.create("res.currency.rate", rate)?;
    let list = tx.create(
        "product.pricelist",
        vals! { "name" => "수출", "currency_id" => dollar },
    )?;
    let customer = vals! { "name" => "Sample Trading", "pricelist_id" => list };
    let customer = tx.create("res.partner", customer)?;
    let help = service(tx, "상담", "0")?;
    let free = tx.xid("account.tax/sale_zero")?;
    let lines = vec![
        Cmd::Create(vals! { "product_id" => help, "quantity" => 3, "unit_price" => dec("99.99") }),
        Cmd::Create(vals! {
            "product_id" => help,
            "quantity" => 1,
            "unit_price" => dec("31.39"),
            "tax_ids" => vec![free],
        }),
    ];
    let vals = vals! { "partner_id" => customer, "user_id" => seller(tx)?, "line_ids" => lines };
    let id = tx.create(order::MODEL, vals)?;
    order::confirm(tx, id)?;
    Ok(id)
}

#[test]
fn thirty_percent_and_the_rest_are_the_whole() -> Res<()> {
    let mut shop = Shop::new()?;
    let id = shop.system(dollars)?;
    shop.system(|tx| {
        assert_eq!(tx.dec(order::MODEL, id, "total")?, dec("361.36"));
        let first = charge(tx, id, 30)?;
        assert_eq!(tx.dec(entry::MODEL, first, "total")?, dec("108.41"));
        assert_eq!(tx.dec(order::MODEL, id, "deposit_open")?, dec("108.41"));
        // One share for each kind of taxes.
        assert_eq!(tx.links(order::MODEL, id, "deposit_ids")?.len(), 2);
        let rest = bill(tx, id)?;
        assert_eq!(tx.dec(entry::MODEL, rest, "total")?, dec("252.95"));
        assert_eq!(standing(tx, id)?, four("none", "done", "361.36", "0"));
        assert_eq!(tx.dec(order::MODEL, id, "deposit_open")?, Dec::ZERO);
        for own in tx.links(order::MODEL, id, "deposit_ids")? {
            assert_eq!(tx.text(deposit::MODEL, own, "state")?, "used");
        }
        Ok(())
    })?;
    shop.end()
}

#[test]
fn a_down_payment_waits_for_the_last_invoice_or_goes_with_the_first() -> Res<()> {
    let mut shop = Shop::new()?;
    let (late, soon) = shop.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let boxes = goods(tx, "포장 상자", "1000", 40)?;
        let late = sell(tx, customer, &[(boxes, 10)])?;
        let soon = sell(tx, customer, &[(boxes, 10)])?;
        for id in [late, soon] {
            charge(tx, id, 30)?;
            ship(tx, id, &[4])?;
        }
        Ok((late, soon))
    })?;
    shop.system(|tx| {
        let first = bill(tx, late)?;
        assert_eq!(tx.dec(entry::MODEL, first, "total")?, dec("4400"));
        let own = line_of(tx, soon, 0)?;
        let row = vals! { "id" => own, "quantity" => 4 };
        let args = vals! { "lines" => vec![Cmd::Create(row)], "takes_deposits" => true };
        tx.run_action(order::MODEL, "invoice_some", &[soon], &args)?;
        assert_eq!(tx.dec(order::MODEL, soon, "deposit_open")?, Dec::ZERO);
        assert_eq!(tx.dec(order::MODEL, soon, "invoiced_total")?, dec("4400"));
        for id in [late, soon] {
            ship(tx, id, &[6])?;
        }
        Ok(())
    })?;
    shop.system(|tx| {
        for (id, rest) in [(late, "3300"), (soon, "6600")] {
            let last = bill(tx, id)?;
            assert_eq!(tx.dec(entry::MODEL, last, "total")?, dec(rest));
            assert_eq!(standing(tx, id)?, four("full", "done", "11000", "0"));
        }
        Ok(())
    })?;
    shop.end()
}

#[test]
fn too_much_in_advance_is_paid_back_when_goods_come_back() -> Res<()> {
    let mut shop = Shop::new()?;
    let id = shop.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let boxes = goods(tx, "포장 상자", "1000", 40)?;
        let id = sell(tx, customer, &[(boxes, 10)])?;
        charge(tx, id, 80)?;
        ship(tx, id, &[10])?;
        Ok(id)
    })?;
    shop.system(|tx| {
        let own = line_of(tx, id, 0)?;
        bring_back(tx, own, 5)
    })?;
    shop.system(|tx| {
        // Five for 5,500 are kept, and 8,800 are paid.
        assert_eq!(standing(tx, id)?, four("full", "due", "8800", "-3300"));
        let last = bill(tx, id)?;
        assert_eq!(tx.text(entry::MODEL, last, "kind")?, "sale_refund");
        assert_eq!(tx.dec(entry::MODEL, last, "total")?, dec("3300"));
        assert_eq!(standing(tx, id)?, four("full", "done", "5500", "0"));
        Ok(())
    })?;
    shop.end()
}

#[test]
fn a_down_payment_that_is_cancelled_later_is_charged_again() -> Res<()> {
    let mut shop = Shop::new()?;
    let id = shop.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let help = service(tx, "상담", "10000")?;
        sell(tx, customer, &[(help, 10)])
    })?;
    shop.system(|tx| {
        let first = charge(tx, id, 50)?;
        bill(tx, id)?;
        assert_eq!(standing(tx, id)?, four("none", "done", "110000", "0"));
        for action in ["reset", "cancel"] {
            tx.run_action(entry::MODEL, action, &[first], &vals! {})?;
        }
        assert_eq!(standing(tx, id)?, four("none", "due", "55000", "55000"));
        bill(tx, id)?;
        assert_eq!(standing(tx, id)?, four("none", "done", "110000", "0"));
        Ok(())
    })?;
    shop.end()
}

#[test]
fn what_makes_no_sense_as_a_down_payment_is_refused() -> Res<()> {
    let mut shop = Shop::new()?;
    shop.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let help = service(tx, "상담", "10000")?;
        let id = sell(tx, customer, &[(help, 10)])?;
        let cases = [
            (vals! { "percent" => 0 }, "0보다 크고 100 이하"),
            (vals! { "percent" => 101 }, "0보다 크고 100 이하"),
            (vals! { "percent" => 10, "amount" => 10 }, "하나만"),
            (
                vals! { "percent" => Value::Null, "amount" => Value::Null },
                "하나만",
            ),
            (vals! { "amount" => 110_001 }, "110,000까지"),
            (vals! { "amount" => -5 }, "0보다 크고"),
        ];
        for (args, words) in cases {
            let tried = tx.attempt(|tx| tx.run_action(order::MODEL, "deposit", &[id], &args));
            let text = refusal(tried);
            assert!(text.contains(words), "{args:?}: {text}");
        }
        charge(tx, id, 100)?;
        assert_eq!(billing::most(tx, id)?, Dec::ZERO);
        // The invoice with the work itself comes to nothing, but it shows what was done.
        bill(tx, id)?;
        assert_eq!(standing(tx, id)?, four("none", "done", "110000", "0"));
        let own = line_of(tx, id, 0)?;
        assert_eq!(tx.dec(line::MODEL, own, "invoiced")?, Dec::from(10));
        Ok(())
    })?;
    shop.end()
}

/// Half of a row would leave the order in the dark about how much was paid in advance.
#[test]
fn a_down_payment_is_refunded_as_a_whole() -> Res<()> {
    let mut shop = Shop::new()?;
    let (id, first) = shop.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let help = service(tx, "상담", "10000")?;
        let id = sell(tx, customer, &[(help, 10)])?;
        Ok((id, charge(tx, id, 50)?))
    })?;
    shop.system(|tx| {
        let item = tx.links(entry::MODEL, first, "item_ids")?[0];
        let args = |quantity: &str| {
            let row = vals! { "id" => item, "quantity" => dec(quantity) };
            vals! { "mode" => "now", "rows" => vec![Cmd::Create(row)] }
        };
        let some = args("0.5");
        let words =
            refusal(tx.attempt(|tx| tx.run_action(entry::MODEL, "reverse", &[first], &some)));
        assert!(words.contains("선급금"), "{words}");
        assert_eq!(tx.dec(order::MODEL, id, "deposit_open")?, dec("55000"));
        tx.run_action(entry::MODEL, "reverse", &[first], &args("1"))?;
        assert_eq!(tx.dec(order::MODEL, id, "deposit_open")?, Dec::ZERO);
        Ok(())
    })?;
    shop.end()
}

/// By what is billed of the work, and with the last won of it at the end. What is shown before is what comes.
#[test]
fn a_down_payment_goes_off_in_step_with_the_work() -> Res<()> {
    let mut shop = Shop::new()?;
    shop.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let work = service(tx, "설치", "0")?;
        let row = vals! {
            "product_id" => work, "quantity" => 1, "unit_price" => dec("1000001"), "invoice_rule" => "amount",
        };
        let vals = vals! {
            "partner_id" => customer, "user_id" => seller(tx)?, "line_ids" => vec![Cmd::Create(row)],
        };
        let id = tx.create(order::MODEL, vals)?;
        order::confirm(tx, id)?;
        charge(tx, id, 30)?;
        let own = line_of(tx, id, 0)?;
        let given = Dec::from(300_000);
        let mut taken = Dec::ZERO;
        for amount in ["333333", "1", "333333", "333334"] {
            let one = || billing::Bill {
                order: id,
                wants: vec![(own, dec(amount))],
                deposits: billing::Deposits::InStep,
                is_claim: false,
            };
            let count = tx.count(entry::MODEL, Domain::All)?;
            let told = billing::preview(tx, &one())?;
            assert_eq!(tx.count(entry::MODEL, Domain::All)?, count);
            let made = billing::create(tx, &[one()])?[0];
            assert_eq!(tx.dec(entry::MODEL, made, "untaxed")?, told.untaxed);
            assert_eq!(tx.dec(entry::MODEL, made, "tax")?, told.tax);
            assert_eq!(tx.dec(entry::MODEL, made, "total")?, told.total);
            taken = taken.add(told.deducted)?;
            entry::post(tx, &[made])?;
        }
        assert_eq!(taken, given);
        assert_eq!(tx.dec(order::MODEL, id, "deposit_open")?, Dec::ZERO);
        assert_eq!(tx.dec(order::MODEL, id, "invoiced_total")?, tx.dec(order::MODEL, id, "total")?);
        Ok(())
    })?;
    shop.end()
}
