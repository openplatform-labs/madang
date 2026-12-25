//! No order is so large that the pages of others can't add it up any more.

use crate::setup::*;
use mbase::Res;
use mkernel::*;

#[test]
fn an_order_stays_below_a_trillion() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        order(tx, shop, &[(paper, "1", "900000000000")])?;
        for lines in [
            vec![(paper, "1", "1000000000000")],
            vec![(paper, "1", "800000000000000")],
            vec![(paper, "1000000000000", "0")],
            vec![(paper, "1000000", "1000000")],
            vec![(paper, "1", "500000000000"), (paper, "1", "500000000000")],
        ] {
            let words = refusal(tx.attempt(|tx| order(tx, shop, &lines)));
            assert!(words.contains("너무 큽니다"), "{lines:?}: {words}");
        }
        Ok(())
    })
}

/// A box of a million sheets counts as a million.
#[test]
fn a_quantity_is_large_in_the_unit_of_the_stock() -> Res<()> {
    let first = |tx: &mut Tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "0")?;
        let piece = tx.link("product.product", paper, "unit_id")?;
        let vals = vals! { "name" => "큰 상자", "root_id" => piece, "size" => 1_000_000 };
        let large = tx.create("uom.uom", vals)?;
        let order = order(tx, shop, &[(paper, "2000000", "0")])?;
        Ok((tx.links(ORDER, order, "line_ids")?[0], large))
    };
    run_twice(first, |tx, (line, large)| {
        let set = tx.attempt(|tx| tx.set(app_purchase::line::MODEL, line, "unit_id", large));
        let words = refusal(set);
        assert!(
            words.contains("'수량'") && words.contains("너무 큽니다"),
            "{words}"
        );
        Ok(())
    })
}
