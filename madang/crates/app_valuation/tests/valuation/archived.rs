//! Goods go back also if the accounts on which they came have been archived since.

use crate::books::{agrees, full};
use crate::shared::*;
use app_account::entry::{self, Kind};
use app_purchase::bill::{self, What};
use mbase::Res;
use mkernel::*;

fn send_back(tx: &mut Tx, transfer: i64, quantity: &str) -> Res<()> {
    let moves = tx.links("stock.transfer", transfer, "move_ids")?;
    let back = app_stock::returns::create(tx, transfer, &[(moves[0], dec(quantity))])?;
    let today = tx.today();
    app_stock::complete::complete(tx, back, today)
}

fn archive_accounts(tx: &mut Tx) -> Res<()> {
    let all = tx.search("account.account", Domain::All)?;
    tx.write("account.account", &all, vals! { "active" => false })
}

#[test]
fn goods_and_their_bill_go_back_to_the_vendor() -> Res<()> {
    let mut db = full()?;
    db.run(&Ctx::system(), |tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let order = ordered(tx, shop, &[(paper, "10", "100")])?;
        let came = receive(tx, order, &["10"])?;
        let today = tx.today();
        let owed = |tx: &mut Tx| -> Res<i64> {
            Ok(bill::create(tx, &[order], What::Owed, Some(today), "")?[0])
        };
        // The vendor asks for more than agreed, so there is an entry for the difference too.
        let made = owed(tx)?;
        let item = tx.links(MOVE, made, "item_ids")?[0];
        tx.set(ITEM, item, "unit_price", dec("103"))?;
        entry::post(tx, &[made])?;
        archive_accounts(tx)?;

        let words = refusal(tx.attempt(|tx| {
            let next = order_of(tx, shop, paper)?;
            receive(tx, next, &["1"])
        }));
        assert!(words.contains("보관한 계정과목"), "{words}");
        send_back(tx, came, "4")?;
        let refund = owed(tx)?;
        entry::post(tx, &[refund])?;
        assert_eq!(Kind::of(tx, refund)?, Kind::PurchaseRefund);
        tx.run_action(MOVE, "reverse", &[made], &vals! {})?;
        Ok(())
    })?;
    db.run(&Ctx::system(), agrees)?;
    db.audit()
}

fn order_of(tx: &mut Tx, vendor: i64, product: i64) -> Res<i64> {
    ordered(tx, vendor, &[(product, "1", "100")])
}

#[test]
fn goods_come_back_from_a_customer() -> Res<()> {
    let mut db = full()?;
    db.run(&Ctx::system(), |tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let order = ordered(tx, shop, &[(paper, "10", "100")])?;
        receive(tx, order, &["10"])?;
        let gone = crate::entries::travel(tx, app_stock::transfer::Kind::Out, paper, "5", "0")?;
        archive_accounts(tx)?;
        send_back(tx, gone, "5")
    })?;
    db.run(&Ctx::system(), agrees)?;
    db.audit()
}
