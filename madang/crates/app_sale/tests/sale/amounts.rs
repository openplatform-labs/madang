//! Work that is invoiced in parts of its amount. However it is divided, the invoices come to the order.

use crate::setup::*;
use app_account::entry;
use app_sale::{billing, line, order};
use mbase::Res;
use mkernel::*;

/// An order for work at this price, which is invoiced by its amount.
fn contract(tx: &mut Tx, price: &str) -> Res<i64> {
    let customer = partner(tx, "모의중공업")?;
    let work = service(tx, "설비 설치", price)?;
    tx.set("product.product", work, "invoice_rule", "amount")?;
    sell(tx, customer, &[(work, 1)])
}

/// Invoices this much before taxes, by the button.
fn some(tx: &mut Tx, id: i64, amount: &str) -> Res<Outcome> {
    let own = line_of(tx, id, 0)?;
    let row = vals! { "id" => own, "amount" => dec(amount) };
    let args = vals! { "lines" => vec![Cmd::Create(row)] };
    tx.run_action(order::MODEL, "invoice_some", &[id], &args)
}

fn last(tx: &mut Tx, id: i64) -> Res<i64> {
    let own = Query::new(field("sale_order_ids").eq(id)).order("id desc");
    Ok(tx.page(entry::MODEL, &own.page(0, 1))?[0])
}

/// Invoiced and still open, before taxes.
fn money(tx: &mut Tx, id: i64) -> Res<[String; 2]> {
    let own = line_of(tx, id, 0)?;
    Ok([
        tx.dec(line::MODEL, own, "invoiced_amount")?.to_string(),
        tx.dec(line::MODEL, own, "open_amount")?.to_string(),
    ])
}

#[test]
fn three_parts_are_the_contract() -> Res<()> {
    let mut shop = Shop::new()?;
    let id = shop.system(|tx| contract(tx, "100000001"))?;
    for (amount, left) in [("55000000", "45000001"), ("33333333", "11666668")] {
        shop.system(|tx| {
            some(tx, id, amount)?;
            let made = last(tx, id)?;
            entry::post(tx, &[made])?;
            assert_eq!(tx.dec(entry::MODEL, made, "untaxed")?, dec(amount));
            assert_eq!(money(tx, id)?[1], left);
            assert_eq!(tx.text(order::MODEL, id, "invoice_state")?, "due");
            Ok(())
        })?;
    }
    shop.system(|tx| {
        bill(tx, id)?;
        assert_eq!(money(tx, id)?, ["100000001", "0"]);
        let total = tx.dec(order::MODEL, id, "total")?;
        assert_eq!(tx.dec(order::MODEL, id, "invoiced_total")?, total);
        assert_eq!(tx.text(order::MODEL, id, "invoice_state")?, "done");
        Ok(())
    })?;
    shop.end()
}

/// Nobody invoices a whole contract by one wrong press.
#[test]
fn the_button_asks_how_much() -> Res<()> {
    let mut shop = Shop::new()?;
    shop.system(|tx| {
        let id = contract(tx, "1000000")?;
        let asked = press(tx, id, "invoice")?;
        assert!(matches!(asked, Outcome::Dialog { .. }), "{asked:?}");
        let other = contract(tx, "1000000")?;
        let words = refusal(
            tx.attempt(|tx| tx.run_action(order::MODEL, "invoice", &[id, other], &vals! {})),
        );
        assert!(words.contains("하나씩"), "{words}");
        let own = line_of(tx, id, 0)?;
        let row = vals! { "id" => own, "quantity" => 1 };
        let args = vals! { "lines" => vec![Cmd::Create(row)] };
        let words =
            refusal(tx.attempt(|tx| tx.run_action(order::MODEL, "invoice_some", &[id], &args)));
        assert!(words.contains("'이번 금액'만"), "{words}");
        let words = refusal(tx.attempt(|tx| some(tx, id, "1000001")));
        assert!(words.contains("1,000,000까지"), "{words}");
        let words = refusal(tx.attempt(|tx| some(tx, id, "0.5")));
        assert!(words.contains("단위로"), "{words}");
        Ok(())
    })?;
    shop.end()
}

#[test]
fn a_contract_grows_and_shrinks_on_the_way() -> Res<()> {
    let mut shop = Shop::new()?;
    let id = shop.system(|tx| {
        let id = contract(tx, "1000000")?;
        some(tx, id, "600000")?;
        let made = last(tx, id)?;
        entry::post(tx, &[made])?;
        Ok(id)
    })?;
    shop.system(|tx| {
        let own = line_of(tx, id, 0)?;
        tx.set(line::MODEL, own, "unit_price", dec("1200000"))?;
        assert_eq!(money(tx, id)?, ["600000", "600000"]);
        tx.set(line::MODEL, own, "unit_price", dec("500000"))?;
        assert_eq!(money(tx, id)?, ["600000", "-100000"]);
        assert_eq!(tx.text(order::MODEL, id, "invoice_state")?, "refund");
        press(tx, id, "invoice")?;
        let back = last(tx, id)?;
        assert_eq!(tx.text(entry::MODEL, back, "kind")?, "sale_refund");
        assert_eq!(tx.dec(entry::MODEL, back, "untaxed")?, dec("100000"));
        assert_eq!(tx.text(order::MODEL, id, "invoice_state")?, "done");
        let words = refusal(tx.attempt(|tx| tx.set(line::MODEL, own, "invoice_rule", "ordered")));
        assert!(words.contains("이미 송장이"), "{words}");
        Ok(())
    })?;
    shop.end()
}

#[test]
fn a_down_payment_goes_off_the_parts() -> Res<()> {
    let mut shop = Shop::new()?;
    let id = shop.system(|tx| {
        let id = contract(tx, "1000000")?;
        tx.run_action(order::MODEL, "deposit", &[id], &vals! { "percent" => 20 })?;
        some(tx, id, "550000")?;
        let bill = billing::due(tx, id)?;
        billing::create(tx, &[bill])?;
        Ok(id)
    })?;
    shop.system(|tx| {
        let rest = last(tx, id)?;
        assert_eq!(tx.dec(entry::MODEL, rest, "total")?, dec("275000"));
        assert_eq!(standing(tx, id)?, four("none", "done", "1100000", "0"));
        assert_eq!(tx.dec(order::MODEL, id, "deposit_open")?, dec("0"));
        Ok(())
    })?;
    shop.end()
}

/// A tax that the price holds already, and a discount.
#[test]
fn parts_with_a_tax_inside_are_exact() -> Res<()> {
    let mut shop = Shop::new()?;
    let id = shop.system(|tx| {
        let id = contract(tx, "1234.57")?;
        let own = line_of(tx, id, 0)?;
        tx.set(line::MODEL, own, "discount", dec("3.33"))?;
        let known = tx.xid("account.tax/sale_standard")?;
        let account = tx.link("account.tax", known, "account_id")?;
        let inside = vals! {
            "name" => "안에 든 세금", "use" => "sale", "kind" => "percent", "amount" => 7,
            "price_included" => true, "account_id" => account,
        };
        let inside = tx.create("account.tax", inside)?;
        tx.set(line::MODEL, own, "tax_ids", vec![inside])?;
        Ok(id)
    })?;
    shop.system(|tx| {
        for part in ["111", "222", "333"] {
            some(tx, id, part)?;
        }
        bill(tx, id)?;
        let total = tx.dec(order::MODEL, id, "total")?;
        assert_eq!(tx.dec(order::MODEL, id, "invoiced_total")?, total);
        assert_eq!(tx.text(order::MODEL, id, "invoice_state")?, "done");
        Ok(())
    })?;
    shop.end()
}

#[test]
fn goods_are_not_invoiced_by_their_amount() -> Res<()> {
    let mut shop = Shop::new()?;
    shop.system(|tx| {
        let boxes = goods(tx, "포장 상자", "1000", 10)?;
        let words =
            refusal(tx.attempt(|tx| tx.set("product.product", boxes, "invoice_rule", "amount")));
        assert!(words.contains("서비스에만"), "{words}");
        let customer = partner(tx, "모의상사")?;
        let id = sell(tx, customer, &[(boxes, 1)])?;
        let own = line_of(tx, id, 0)?;
        let words = refusal(tx.attempt(|tx| tx.set(line::MODEL, own, "invoice_rule", "amount")));
        assert!(words.contains("선급금 청구"), "{words}");
        Ok(())
    })?;
    shop.end()
}
