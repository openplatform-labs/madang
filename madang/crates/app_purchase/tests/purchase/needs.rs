//! What is missing becomes requests to the vendors.

use crate::setup::*;
use app_purchase::reorder::{Asked, ask};
use app_stock::reorder::{MODEL as RULE, needs};
use mbase::Res;
use mkernel::*;

fn rule(tx: &mut Tx, product: i64, min: i64, max: i64) -> Res<i64> {
    let warehouse = tx.find("stock.warehouse", Domain::All)?;
    let vals = vals! {
        "product_id" => product,
        "warehouse_id" => warehouse,
        "min" => min,
        "max" => max,
    };
    tx.create(RULE, vals)
}

fn asked(tx: &mut Tx) -> Res<Asked> {
    let needs = needs(tx, None)?;
    ask(tx, &needs)
}

#[test]
fn a_need_goes_to_its_vendor_once() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let pen = product(tx, "연필", "30")?;
        let string = product(tx, "끈", "10")?;
        offer(tx, shop, paper, "1", "80")?;
        offer(tx, shop, paper, "30", "70")?;
        let dozen = offer(tx, shop, pen, "1", "300")?;
        let unit = tx.xid("base.unit/dozen")?;
        tx.set("product.supplierinfo", dozen, "unit_id", unit)?;
        let first = rule(tx, paper, 10, 20)?;
        assert_eq!(tx.link(RULE, first, "vendor_id")?, Some(shop));
        rule(tx, pen, 10, 20)?;
        rule(tx, string, 5, 5)?;
        let made = asked(tx)?;
        assert_eq!(made.orders.len(), 1);
        assert_eq!(made.without_vendor, [string]);
        let order = made.orders[0];
        let own = lines(tx, order)?;
        assert_eq!(tx.dec(LINE, own[0], "quantity")?, dec("20"));
        assert_eq!(tx.dec(LINE, own[0], "unit_price")?, dec("80"));
        // Sold by the dozen, so there are some more than needed.
        assert_eq!(tx.dec(LINE, own[1], "quantity")?, dec("2"));
        // What is asked for isn't missing any more.
        assert_eq!(tx.dec(RULE, first, "planned")?, dec("20"));
        assert_eq!(asked(tx)?.orders, Vec::<i64>::new());
        // More of the same makes the line bigger, and the price is that for all of it.
        tx.write(RULE, &[first], vals! { "min" => 25, "max" => 40 })?;
        assert_eq!(asked(tx)?.orders, [order]);
        assert_eq!(lines(tx, order)?.len(), 2);
        assert_eq!(tx.dec(LINE, own[0], "quantity")?, dec("40"));
        assert_eq!(tx.dec(LINE, own[0], "unit_price")?, dec("70"));
        // On the way it is still not missing.
        confirm(tx, order)?;
        assert_eq!(tx.dec(RULE, first, "planned")?, dec("0"));
        assert_eq!(asked(tx)?.orders, Vec::<i64>::new());
        Ok(())
    })
}

#[test]
fn a_vendor_that_only_sells_many() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        offer(tx, shop, paper, "100", "50")?;
        rule(tx, paper, 5, 10)?;
        let order = asked(tx)?.orders[0];
        let line = lines(tx, order)?[0];
        assert_eq!(tx.dec(LINE, line, "quantity")?, dec("100"));
        assert_eq!(tx.dec(LINE, line, "unit_price")?, dec("50"));
        Ok(())
    })
}
