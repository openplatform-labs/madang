//! From the quotation to the money, with what usually comes in between.

use crate::setup::*;
use app_account::entry;
use app_sale::{line, order};
use app_stock::{complete, returns, transfer};
use mbase::{Dec, Res};
use mkernel::*;

#[test]
fn an_order_goes_out_in_two_parts_and_is_paid_in_two() -> Res<()> {
    let mut shop = Shop::new()?;
    let ann = shop.people.ann;
    let (customer, boxes, setup) = shop.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let boxes = goods(tx, "포장 상자", "1200", 6)?;
        Ok((customer, boxes, service(tx, "설치", "50000")?))
    })?;
    let id = shop.as_user(ann, |tx| {
        let id = quote(tx, customer, &[(boxes, 10), (setup, 1)])?;
        assert_eq!(tx.dec(order::MODEL, id, "untaxed")?, dec("62000"));
        assert_eq!(tx.dec(order::MODEL, id, "total")?, dec("68200"));
        assert_eq!(tx.link(order::MODEL, id, "user_id")?, Some(ann));
        press(tx, id, "send")?;
        press(tx, id, "confirm")?;
        assert_eq!(tx.text(order::MODEL, id, "state")?, "confirmed");
        assert_eq!(tx.date(order::MODEL, id, "confirmed_on")?, Some(tx.today()));
        // What is done by the hour or the piece of work can be invoiced with the order, goods when they are gone.
        assert_eq!(standing(tx, id)?, four("waiting", "due", "0", "55000"));
        Ok(id)
    })?;
    shop.system(|tx| {
        assert!(tx.flag("res.partner", customer, "is_customer")?);
        ship(tx, id, &[6])
    })?;
    let first = shop.system(|tx| {
        let own = line_of(tx, id, 0)?;
        assert_eq!(tx.dec(line::MODEL, own, "delivered")?, Dec::from(6));
        assert_eq!(tx.dec(line::MODEL, own, "planned")?, Dec::from(4));
        assert_eq!(standing(tx, id)?, four("partial", "due", "0", "62920"));
        bill(tx, id)
    })?;
    shop.system(|tx| {
        assert_eq!(standing(tx, id)?, four("partial", "waiting", "62920", "0"));
        assert_eq!(tx.text(entry::MODEL, first, "origin")?, "S2612-00001");
        assert_eq!(tx.links(entry::MODEL, first, "sale_order_ids")?, vec![id]);
        for amount in ["20000", "42920"] {
            let args = vals! { "amount" => dec(amount) };
            tx.run_action(entry::MODEL, "pay", &[first], &args)?;
        }
        assert_eq!(tx.text(entry::MODEL, first, "payment_state")?, "paid");
        receive(tx, boxes, 20)
    })?;
    shop.system(|tx| {
        let rest = open_deliveries(tx, id)?;
        assert_eq!(rest.len(), 1);
        ship(tx, id, &[4])
    })?;
    shop.system(|tx| {
        assert_eq!(standing(tx, id)?, four("full", "due", "62920", "5280"));
        bill(tx, id)?;
        assert_eq!(standing(tx, id)?, four("full", "done", "68200", "0"));
        Ok(())
    })?;
    shop.end()
}

#[test]
fn what_comes_back_is_refunded_and_not_sent_again() -> Res<()> {
    let mut shop = Shop::new()?;
    let id = shop.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let boxes = goods(tx, "포장 상자", "1000", 20)?;
        let id = sell(tx, customer, &[(boxes, 10)])?;
        ship(tx, id, &[10])?;
        Ok(id)
    })?;
    shop.system(|tx| bill(tx, id))?;
    shop.system(|tx| {
        let own = line_of(tx, id, 0)?;
        bring_back(tx, own, 3)
    })?;
    let refund = shop.system(|tx| {
        let own = line_of(tx, id, 0)?;
        assert_eq!(tx.dec(line::MODEL, own, "delivered")?, Dec::from(7));
        assert_eq!(tx.dec(line::MODEL, own, "returned")?, Dec::from(3));
        assert_eq!(tx.dec(line::MODEL, own, "missing")?, Dec::ZERO);
        assert_eq!(tx.dec(line::MODEL, own, "expected")?, Dec::from(7));
        assert_eq!(standing(tx, id)?, four("full", "refund", "11000", "-3300"));
        bill(tx, id)
    })?;
    shop.system(|tx| {
        assert_eq!(tx.text(entry::MODEL, refund, "kind")?, "sale_refund");
        assert_eq!(tx.dec(entry::MODEL, refund, "total")?, dec("3300"));
        assert_eq!(standing(tx, id)?, four("full", "done", "7700", "0"));
        Ok(())
    })?;
    shop.end()
}

/// The customer brings three back and takes two of them again after all.
#[test]
fn what_goes_once_more_is_delivered_and_invoiced() -> Res<()> {
    let mut shop = Shop::new()?;
    let id = shop.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let boxes = goods(tx, "포장 상자", "1000", 20)?;
        let id = sell(tx, customer, &[(boxes, 10)])?;
        ship(tx, id, &[10])?;
        Ok(id)
    })?;
    shop.system(|tx| bill(tx, id))?;
    let again = shop.system(|tx| {
        let own = line_of(tx, id, 0)?;
        bring_back(tx, own, 3)?;
        let back = field("sale_line_id")
            .eq(own)
            .and(field("return_of_id").is_set());
        let back = tx.find("stock.move", back)?.unwrap();
        let from = tx.link("stock.move", back, "transfer_id")?.unwrap();
        returns::create(tx, from, &[(back, Dec::from(2))])
    })?;
    shop.system(|tx| {
        let own = line_of(tx, id, 0)?;
        assert_eq!(tx.dec(line::MODEL, own, "delivered")?, Dec::from(7));
        assert_eq!(tx.dec(line::MODEL, own, "planned")?, Dec::from(2));
        assert_eq!(tx.dec(line::MODEL, own, "missing")?, Dec::ZERO);
        let today = tx.today();
        complete::complete(tx, again, today)
    })?;
    shop.system(|tx| {
        let own = line_of(tx, id, 0)?;
        assert_eq!(tx.dec(line::MODEL, own, "delivered")?, Dec::from(9));
        assert_eq!(tx.dec(line::MODEL, own, "returned")?, Dec::from(1));
        assert_eq!(tx.dec(line::MODEL, own, "planned")?, Dec::ZERO);
        assert_eq!(tx.dec(line::MODEL, own, "expected")?, Dec::from(9));
        assert_eq!(standing(tx, id)?, four("full", "refund", "11000", "-1100"));
        Ok(())
    })?;
    shop.end()
}

#[test]
fn an_invoice_that_is_refunded_can_be_made_again() -> Res<()> {
    let mut shop = Shop::new()?;
    let id = shop.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let help = service(tx, "상담", "33333")?;
        sell(tx, customer, &[(help, 3)])
    })?;
    let first = shop.system(|tx| bill(tx, id))?;
    shop.system(|tx| {
        let args = vals! { "mode" => "now" };
        tx.run_action(entry::MODEL, "reverse", &[first], &args)?;
        assert_eq!(standing(tx, id)?, four("none", "due", "0", "109999"));
        bill(tx, id)?;
        assert_eq!(standing(tx, id)?, four("none", "done", "109999", "0"));
        Ok(())
    })?;
    shop.end()
}

#[test]
fn a_customer_abroad_pays_in_dollars() -> Res<()> {
    let mut shop = Shop::new()?;
    let id = shop.system(|tx| {
        let dollar = tx.xid("base.currency/USD")?;
        tx.set("res.currency", dollar, "active", true)?;
        for (date, value) in [("2026-12-01", "1400"), ("2026-12-20", "1500")] {
            let rate =
                vals! { "currency_id" => dollar, "date" => day(date), "value" => dec(value) };
            tx.create("res.currency.rate", rate)?;
        }
        let list = vals! { "name" => "수출", "currency_id" => dollar };
        let list = tx.create("product.pricelist", list)?;
        let vals = vals! {
            "name" => "Sample Trading",
            "pricelist_id" => list,
            "sale_tax_ids" => vec![tx.xid("account.tax/sale_zero")?],
        };
        let customer = tx.create("res.partner", vals)?;
        let boxes = goods(tx, "포장 상자", "4200", 100)?;
        let id = quote(tx, customer, &[(boxes, 10)])?;
        assert_eq!(tx.link(order::MODEL, id, "currency_id")?, Some(dollar));
        assert_eq!(tx.dec(order::MODEL, id, "total")?, dec("28"));
        // Another day has another rate, and nobody has agreed on the price yet.
        tx.set(order::MODEL, id, "date", day("2026-12-05"))?;
        press(tx, id, "reprice")?;
        assert_eq!(tx.dec(order::MODEL, id, "total")?, dec("30"));
        assert_eq!(tx.dec(order::MODEL, id, "book_untaxed")?, dec("42000"));
        order::confirm(tx, id)?;
        ship(tx, id, &[10])?;
        Ok(id)
    })?;
    shop.system(|tx| {
        let made = bill(tx, id)?;
        assert_eq!(tx.link_label(entry::MODEL, made, "currency_id")?, "USD");
        assert_eq!(tx.dec(entry::MODEL, made, "total")?, dec("30"));
        assert_eq!(standing(tx, id)?, four("full", "done", "30", "0"));
        Ok(())
    })?;
    shop.end()
}

#[test]
fn services_are_invoiced_as_far_as_they_are_done() -> Res<()> {
    let mut shop = Shop::new()?;
    let ann = shop.people.ann;
    let (customer, help) = shop.system(|tx| {
        let help = service(tx, "상담", "40000")?;
        tx.set("product.product", help, "invoice_rule", "delivered")?;
        Ok((partner(tx, "모의상사")?, help))
    })?;
    let id = shop.as_user(ann, |tx| sell(tx, customer, &[(help, 5)]))?;
    shop.as_user(ann, |tx| {
        assert_eq!(standing(tx, id)?, four("none", "waiting", "0", "0"));
        let own = line_of(tx, id, 0)?;
        let done = |quantity: i64| {
            let row = vals! { "id" => own, "quantity" => quantity };
            vals! { "lines" => vec![Cmd::Create(row)] }
        };
        tx.run_action(order::MODEL, "serve", &[id], &done(2))?;
        assert_eq!(standing(tx, id)?, four("none", "due", "0", "88000"));
        let too_much = tx.attempt(|tx| tx.run_action(order::MODEL, "serve", &[id], &done(6)));
        assert!(refusal(too_much).contains("0부터 주문한 수량까지"));
        Ok(())
    })?;
    shop.end()
}

#[test]
fn what_the_order_says_reaches_the_packers() -> Res<()> {
    let mut shop = Shop::new()?;
    shop.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let boxes = goods(tx, "포장 상자", "1000", 30)?;
        let id = sell(tx, customer, &[(boxes, 10)])?;
        let own = line_of(tx, id, 0)?;
        let out = tx.links(order::MODEL, id, "transfer_ids")?[0];
        assert_eq!(tx.text(transfer::MODEL, out, "sale_wording")?, "");
        tx.set(line::MODEL, own, "name", "뚜껑에 스티커")?;
        let wanted = "포장 상자: 뚜껑에 스티커";
        assert_eq!(tx.text(transfer::MODEL, out, "sale_wording")?, wanted);
        ship(tx, id, &[10])?;
        // The papers of what has left may still be put right.
        tx.set(line::MODEL, own, "name", "옆면에 스티커")?;
        let wanted = "포장 상자: 옆면에 스티커";
        assert_eq!(tx.text(transfer::MODEL, out, "sale_wording")?, wanted);
        Ok(())
    })?;
    shop.end()
}

#[test]
fn a_customer_abroad_pays_no_tax_unless_somebody_says_so() -> Res<()> {
    let mut shop = Shop::new()?;
    let id = shop.system(|tx| {
        let vals = vals! {
            "name" => "Sample Trading",
            "country_id" => tx.xid("base.country/US")?,
        };
        let customer = tx.create("res.partner", vals)?;
        let help = service(tx, "상담", "1000")?;
        quote(tx, customer, &[(help, 3), (help, 2)])
    })?;
    shop.system(|tx| {
        let zero = tx.xid("account.tax/sale_zero")?;
        let usual = tx.xid("account.tax/sale_standard")?;
        let lines = tx.links(order::MODEL, id, "line_ids")?;
        for own in &lines {
            assert_eq!(tx.links(line::MODEL, *own, "tax_ids")?, [zero]);
        }
        assert_eq!(tx.dec(order::MODEL, id, "total")?, dec("5000"));
        tx.set(line::MODEL, lines[1], "tax_ids", vec![usual])?;
        tx.set(line::MODEL, lines[1], "quantity", 4)?;
        assert_eq!(tx.links(line::MODEL, lines[1], "tax_ids")?, [usual]);
        assert_eq!(tx.dec(order::MODEL, id, "total")?, dec("7400"));
        order::confirm(tx, id)?;
        let made = bill(tx, id)?;
        assert_eq!(tx.dec(entry::MODEL, made, "total")?, dec("7400"));
        // Somebody at home pays them again.
        let home = partner(tx, "모의상사")?;
        let help = tx.link(line::MODEL, lines[0], "product_id")?.unwrap();
        let next = quote(tx, home, &[(help, 1)])?;
        assert_eq!(tx.dec(order::MODEL, next, "total")?, dec("1100"));
        Ok(())
    })?;
    shop.end()
}

/// What the order has refunded can't be refunded once more from the invoice.
#[test]
fn a_refund_of_the_order_counts_on_its_invoice() -> Res<()> {
    let mut shop = Shop::new()?;
    let id = shop.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let boxes = goods(tx, "포장 상자", "1000", 20)?;
        let id = sell(tx, customer, &[(boxes, 10)])?;
        ship(tx, id, &[10])?;
        Ok(id)
    })?;
    let first = shop.system(|tx| bill(tx, id))?;
    shop.system(|tx| {
        let own = line_of(tx, id, 0)?;
        bring_back(tx, own, 3)
    })?;
    shop.system(|tx| bill(tx, id))?;
    shop.system(|tx| {
        let left = app_account::invoice::refundable(tx, first)?;
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].1, Dec::from(7));
        let args = vals! { "mode" => "now" };
        tx.run_action(entry::MODEL, "reverse", &[first], &args)?;
        assert!(app_account::invoice::refundable(tx, first)?.is_empty());
        assert_eq!(standing(tx, id)?, four("full", "due", "0", "7700"));
        Ok(())
    })?;
    shop.end()
}

/// One refund for goods of two invoices. Together the refunds stay below what was invoiced.
#[test]
fn a_refund_over_two_invoices_leaves_no_way_to_refund_more() -> Res<()> {
    let mut shop = Shop::new()?;
    let id = shop.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let boxes = goods(tx, "포장 상자", "1000", 20)?;
        sell(tx, customer, &[(boxes, 10)])
    })?;
    let mut invoices = Vec::new();
    for quantity in [4, 6] {
        invoices.push(shop.system(|tx| {
            ship(tx, id, &[quantity])?;
            bill(tx, id)
        })?);
    }
    shop.system(|tx| {
        let own = line_of(tx, id, 0)?;
        let gone = field("sale_line_id").eq(own);
        for gone in tx.search("stock.move", gone)? {
            let quantity = tx.dec("stock.move", gone, "done")?.min(Dec::from(5));
            let from = tx.link("stock.move", gone, "transfer_id")?.unwrap();
            let back = returns::create(tx, from, &[(gone, quantity)])?;
            let today = tx.today();
            complete::complete(tx, back, today)?;
        }
        Ok(())
    })?;
    shop.system(|tx| {
        let refund = bill(tx, id)?;
        assert_eq!(tx.dec(entry::MODEL, refund, "total")?, dec("9900"));
        Ok(())
    })?;
    shop.system(|tx| {
        let mut left = Dec::ZERO;
        for own in &invoices {
            for (_, quantity) in app_account::invoice::refundable(tx, *own)? {
                left = left.add(quantity)?;
            }
        }
        assert_eq!(left, Dec::ONE);
        Ok(())
    })?;
    shop.end()
}
