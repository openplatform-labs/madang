//! What a module above this one does with it.

use crate::setup::*;
use app_account::category::{self, Purpose};
use app_account::entry::{self, Kind, LINE, MODEL};
use app_account::invoice;
use mbase::{Error, Res};
use mkernel::*;

const ORDER: &str = "test.order.line";

/// Orders whose lines are billed, as sales and purchases do it.
fn orders(b: &mut Builder) -> Res<()> {
    b.model(ORDER, "주문 줄")
        .field("name", text("이름").required())
        .field("item_ids", one2many("송장 품목", LINE, "order_line_id"))
        .field("billed", decimal("청구한 수량").stored())
        .compute(
            &["billed"],
            billed,
            &[
                "item_ids.quantity",
                "item_ids.item_of.state",
                "item_ids.item_of.kind",
            ],
        )
        .done()?;
    b.extend(LINE)
        .field(
            "order_line_id",
            many2one("주문 줄", ORDER).indexed().on_delete_restrict(),
        )
        .done()?;
    b.extend(MODEL)
        .field("approved", boolean("승인"))
        .field("seen", text("확인"))
        .before("post", ask_approval)
        .after("post", note_number)
        .done()
}

fn billed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut sum = mbase::Dec::ZERO;
        for item in tx.links(ORDER, *id, "item_ids")? {
            if tx.text(LINE, item, "item_of.state")? == "cancelled" {
                continue;
            }
            let quantity = tx.dec(LINE, item, "quantity")?;
            sum = match tx.text(LINE, item, "item_of.kind")?.as_str() {
                "sale_refund" => sum.sub(quantity)?,
                _ => sum.add(quantity)?,
            };
        }
        tx.assign(ORDER, *id, "billed", sum)?;
    }
    Ok(())
}

fn ask_approval(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        assert_eq!(tx.text(MODEL, *id, "name")?, "");
        if tx.text(MODEL, *id, "kind")? == "sale_invoice" && !tx.flag(MODEL, *id, "approved")? {
            return Err(Error::Invalid("먼저 승인을 받으십시오.".to_string()));
        }
    }
    Ok(())
}

fn note_number(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let name = tx.text(MODEL, *id, "name")?;
        let count = tx.links(MODEL, *id, "line_ids")?.len();
        tx.set(MODEL, *id, "seen", format!("{name}: {count}"))?;
    }
    Ok(())
}

#[test]
fn own_fields_go_through_invoice_and_refund() -> Res<()> {
    let mut db = with(orders)?;
    db.run(&Ctx::system(), |tx| {
        let partner = partner(tx, "가온상사")?;
        let order = tx.create(ORDER, vals! { "name" => "책상 5개" })?;
        let items = vec![item("책상", "5", "1000").set("order_line_id", order)];
        let vals = vals! { "partner_id" => partner, "approved" => true, "invoice_date" => day("2026-11-01") };
        let id = invoice::create(tx, Kind::SaleInvoice, vals, items)?;
        assert_eq!(tx.dec(ORDER, order, "billed")?, dec("5"));
        entry::post(tx, &[id])?;
        let args = vals! { "mode" => "draft" };
        tx.run_action(MODEL, "reverse", &[id], &args)?;
        let refund = tx.links(MODEL, id, "reversal_ids")?[0];
        assert_eq!(tx.dec(ORDER, order, "billed")?, dec("0"));
        let item = tx.links(MODEL, refund, "item_ids")?[0];
        tx.set(LINE, item, "quantity", dec("2"))?;
        entry::post(tx, &[refund])?;
        assert_eq!(tx.dec(ORDER, order, "billed")?, dec("3"));
        Ok(())
    })?;
    db.audit()
}

#[test]
fn work_around_the_posting_is_done_or_nothing_is() -> Res<()> {
    let mut db = with(orders)?;
    db.run(&Ctx::system(), |tx| {
        let partner = partner(tx, "가온상사")?;
        let id = draft(
            tx,
            Kind::SaleInvoice,
            partner,
            "2026-11-01",
            vec![item("책상", "1", "10")],
        )?;
        let words = refusal(tx.attempt(|tx| entry::post(tx, &[id])));
        assert_eq!(words, "먼저 승인을 받으십시오.");
        assert_eq!(tx.text(MODEL, id, "state")?, "draft");
        tx.set(MODEL, id, "approved", true)?;
        entry::post(tx, &[id])?;
        assert_eq!(tx.text(MODEL, id, "seen")?, "SI/2026/00001: 3");
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_category_uses_the_account_of_the_one_above() -> Res<()> {
    run(|tx| {
        let goods = tx.xid("base.category/goods")?;
        let paper = vals! { "name" => "종이", "parent_id" => goods };
        let paper = tx.create("product.category", paper)?;
        let sheet = vals! { "name" => "도화지", "category_id" => paper };
        let sheet = tx.create("product.product", sheet)?;
        let (usual, own) = (account(tx, "4010")?, account(tx, "4020")?);
        assert_eq!(category::account_for(tx, sheet, Purpose::Revenue)?, usual);
        tx.set("product.category", paper, "revenue_id", own)?;
        assert_eq!(category::account_for(tx, sheet, Purpose::Revenue)?, own);
        assert_eq!(category::find(tx, goods, Purpose::Revenue)?, Some(usual));
        tx.set("product.category", goods, "stock_id", Value::Null)?;
        assert_eq!(category::find_for(tx, sheet, Purpose::Stock)?, None);
        let words = refusal(category::account_for(tx, sheet, Purpose::Stock));
        assert!(words.contains("재고 계정"), "{words}");
        let wrong = account(tx, "6010")?;
        let result = tx.attempt(|tx| tx.set("product.category", paper, "stock_id", wrong));
        assert!(!refusal(result).starts_with("not refused"));
        Ok(())
    })
}

/// Goods wait in transit until the stock takes them; the rest is spent.
#[test]
fn a_bill_knows_what_is_kept_in_stock() -> Res<()> {
    run(|tx| {
        let vendor = partner(tx, "나래물산")?;
        let mut items = Vec::new();
        for (name, kind) in [("도화지", "goods"), ("인쇄", "service")] {
            let vals = vals! { "name" => name, "type" => kind };
            let product = tx.create("product.product", vals)?;
            items.push(vals! { "product_id" => product, "unit_price" => dec("100") });
            let stocked = tx.flag("product.product", product, "is_stocked")?;
            assert_eq!(stocked, kind == "goods");
        }
        let id = draft(tx, Kind::PurchaseBill, vendor, "2026-11-01", items)?;
        entry::post(tx, &[id])?;
        let codes: Vec<String> = ledger(tx, id)?.into_iter().map(|line| line.0).collect();
        assert_eq!(codes[0], "2090");
        assert!(codes[1].starts_with('6'), "{codes:?}");
        Ok(())
    })
}
