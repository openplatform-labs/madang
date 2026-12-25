//! With whom and about what an order can be given, and that its days stay as they were.

use crate::setup::*;
use app_purchase::USER;
use app_purchase::bill::{self, What};
use app_purchase::order::steps;
use mbase::{Json, Res};
use mkernel::*;
use mui::testing::{Browser, user};

const PARTNER: &str = "res.partner";
const PRODUCT: &str = "product.product";

#[test]
fn nothing_archived_is_ordered() -> Res<()> {
    run(|tx| {
        let shop = vendor(tx, "가온지업")?;
        let (paper, ink) = (product(tx, "도화지", "90")?, product(tx, "잉크", "10")?);
        let asked = order(tx, shop, &[(paper, "10", "100"), (ink, "1", "10")])?;
        let waiting = order(tx, shop, &[(paper, "1", "100"), (ink, "1", "10")])?;
        for (model, id, name) in [(PARTNER, shop, "가온지업"), (PRODUCT, ink, "잉크")] {
            tx.set(model, id, "active", false)?;
            let today = tx.today();
            for words in [
                refusal(tx.attempt(|tx| confirm(tx, asked))),
                refusal(tx.attempt(|tx| {
                    tx.set(ORDER, waiting, "state", "to_approve")?;
                    steps::approve(tx, waiting, today)
                })),
            ] {
                assert!(words.contains("보관한") && words.contains(name), "{words}");
            }
            tx.set(model, id, "active", true)?;
        }
        confirm(tx, asked)?;
        Ok(())
    })
}

#[test]
fn an_order_is_finished_also_if_everything_of_it_is_archived() -> Res<()> {
    let first = |tx: &mut Tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let order = ordered(tx, shop, &[(paper, "10", "100")])?;
        Ok((order, shop, paper))
    };
    run_twice(first, |tx, (order, shop, paper)| {
        tx.set(PARTNER, shop, "active", false)?;
        tx.set(PRODUCT, paper, "active", false)?;
        let today = tx.today();
        let bill = |tx: &mut Tx| -> Res<i64> {
            let made = bill::create(tx, &[order], What::Owed, Some(today), "")?[0];
            app_account::entry::post(tx, &[made])?;
            Ok(made)
        };
        let came = receive(tx, order, &["10"])?;
        let paid = bill(tx)?;
        tx.run_action(MOVE, "pay", &[paid], &vals! {})?;
        send_back(tx, came, "4")?;
        let refund = bill(tx)?;
        assert_eq!(tx.text(MOVE, refund, "kind")?, "purchase_refund");
        Ok(())
    })
}

#[test]
fn the_days_of_an_order_stay() -> Res<()> {
    let first = |tx: &mut Tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        let order = order(tx, shop, &[(paper, "10", "100")])?;
        tx.set(ORDER, order, "date", day("2026-12-20"))?;
        confirm(tx, order)?;
        Ok(order)
    };
    run_twice(first, |tx, order| {
        let mut tampered = |name: &str, to: &str| {
            let result = tx.attempt(|tx| tx.set(ORDER, order, name, day(to)));
            refusal(result)
        };
        assert!(tampered("date", "2026-12-01").contains("'요청일'"));
        assert!(tampered("ordered_date", "2026-12-01").contains("'발주일'"));
        steps::cancel(tx, order)?;
        steps::reopen(tx, order)?;
        assert_eq!(tx.date(ORDER, order, "ordered_date")?, None);
        tx.set(ORDER, order, "date", day("2026-12-01"))?;
        confirm(tx, order)?;
        Ok(())
    })
}

/// The form doesn't offer it, and what a browser sends all the same is not taken.
#[test]
fn a_browser_changes_no_day_of_an_order() -> Res<()> {
    let app = mui::testing::open(&[
        app_base::MODULE,
        app_stock::MODULE,
        app_account::MODULE,
        app_purchase::MODULE,
    ])?;
    let buyer = user(&app, "buyer", &[USER])?;
    let id = app.run(&Ctx::system(), |tx| {
        let shop = vendor(tx, "가온지업")?;
        let paper = product(tx, "도화지", "90")?;
        ordered(tx, shop, &[(paper, "10", "100")])
    })?;
    for (name, reason) in [
        ("date", "되돌렸습니다: 요청일"),
        ("ordered_date", "고칠 수 없는 항목"),
    ] {
        let mut browser = Browser::of(&app, buyer)?;
        browser.visit(&format!("form/{ORDER}/{id}"))?;
        browser.press("main", "edit", "action", &[])?;
        browser.put("main", &format!("/draft/{name}"), Json::from("2026-12-01"));
        browser.press("main", "save", "action", &[])?;
        let notice = browser.data("main", "/notice").to_string();
        assert!(notice.contains(reason), "{notice}");
        app.run(&Ctx::system(), |tx| {
            assert_eq!(tx.date(ORDER, id, name)?, Some(tx.today()));
            Ok(())
        })?;
    }
    Ok(())
}
