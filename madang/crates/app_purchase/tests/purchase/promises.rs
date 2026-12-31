//! What an order still binds us to pay: `line::promised`.

use crate::setup::*;
use app_account::entry;
use app_purchase::bill::{What, create};
use app_purchase::line::promised;
use app_purchase::order::steps;
use mbase::Res;
use mkernel::*;

fn told(tx: &mut Tx, order: i64) -> Res<String> {
    let line = lines(tx, order)?[0];
    Ok(promised(tx, line)?.to_string())
}

#[test]
fn goods_leave_it_when_they_come() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let order = order(tx, shop, &[(paper, "10", "100")])?;
        assert_eq!(told(tx, order)?, "0");
        confirm(tx, order)?;
        assert_eq!(told(tx, order)?, "1000");
        let came = receive(tx, order, &["4"])?;
        assert_eq!(told(tx, order)?, "600");
        let made = create(tx, &[order], What::Owed, Some(day("2026-12-24")), "")?;
        entry::post(tx, &made)?;
        assert_eq!(told(tx, order)?, "600");
        send_back(tx, came, "1")?;
        assert_eq!(told(tx, order)?, "600");
        steps::stop(tx, order)?;
        assert_eq!(told(tx, order)?, "0");
        Ok(())
    })
}

/// What can't be split evenly is still all there once it is open again.
#[test]
fn a_third_of_a_price_is_rounded_to_the_won() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let work = vals! { "name" => "가공", "type" => "service" };
        let work = tx.create("product.product", work)?;
        let order = ordered(tx, shop, &[(work, "3", "33.4")])?;
        assert_eq!(told(tx, order)?, "100");
        let made = create(tx, &[order], What::Owed, Some(day("2026-12-24")), "")?[0];
        let item = tx.links(MOVE, made, "item_ids")?[0];
        tx.set(ITEM, item, "quantity", 1)?;
        assert_eq!(told(tx, order)?, "100");
        entry::post(tx, &[made])?;
        assert_eq!(told(tx, order)?, "67");
        tx.run_action(MOVE, "reset", &[made], &Vals::new())?;
        assert_eq!(told(tx, order)?, "100");
        Ok(())
    })
}
