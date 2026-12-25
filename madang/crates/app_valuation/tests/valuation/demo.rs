//! The invented company with everything that this module and buying add to it.

use crate::books::{agrees, balance, full, plain};
use mbase::{Dec, Res};
use mkernel::*;

#[test]
fn the_books_of_the_demo_agree_with_its_stock() -> Res<()> {
    let mut db = full()?;
    db.run(&Ctx::system(), app_purchase::demo::load)?;
    db.run(&Ctx::system(), app_valuation::demo::load)?;
    db.run(&Ctx::system(), agrees)?;
    db.audit()?;
    db.run(&Ctx::system(), |tx| {
        // What was there from the beginning is no income.
        let gap = balance(tx, "5030")?;
        assert!(gap.abs()? < Dec::from(50_000), "{gap}");
        // The accountant sees with whom something is still open.
        let nobody = field("account_id.code")
            .eq("2090")
            .and(field("partner_id").is_empty());
        assert_eq!(tx.count(crate::shared::ITEM, nobody)?, 0);
        Ok(())
    })
}

#[test]
fn it_needs_no_orders() -> Res<()> {
    let mut db = plain()?;
    db.run(&Ctx::system(), app_valuation::demo::load)?;
    db.run(&Ctx::system(), agrees)?;
    db.audit()
}
