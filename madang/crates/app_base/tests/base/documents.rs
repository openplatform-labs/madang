//! Lines of documents compute their prices in fields, so what such a computation reads must be declared. The kernel checks
//! that here.

use crate::setup::{dec, with};
use app_base::{currency, demo, pricelist, unit, vendor};
use mbase::{Dec, Res, Round};
use mkernel::*;

type Compute = fn(&mut Tx, &[i64]) -> Res<()>;

fn module(b: &mut Builder) -> Res<()> {
    let price = |label: &str, compute: Compute, reads: &[&str]| {
        let deps = ["product_id", "partner_id", "quantity"];
        decimal(label)
            .compute(compute, &deps)
            .reads(reads)
            .reads(&["product_id.unit_id"])
            .stored()
    };
    b.model("test.line", "주문 품목")
        .field("product_id", many2one("상품", "product.product").required())
        .field("partner_id", many2one("거래처", "res.partner"))
        .field("quantity", decimal("수량").default(1))
        .field("price", price("판매 단가", selling_price, pricelist::READS))
        .field("cost", price("매입 단가", buying_price, vendor::READS))
        .field("won", price("원화 단가", in_won, currency::READS))
        .field("dozens", price("다스", dozens, unit::READS))
        .done()
}

/// The product, its unit and the quantity on a line.
fn wanted(tx: &mut Tx, line: i64) -> Res<(i64, i64, Dec)> {
    let product = tx.link("test.line", line, "product_id")?.unwrap_or(0);
    let unit = tx.link("product.product", product, "unit_id")?.unwrap_or(0);
    Ok((product, unit, tx.dec("test.line", line, "quantity")?))
}

fn selling_price(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let list = match tx.link("test.line", *id, "partner_id")? {
            Some(partner) => pricelist::for_partner(tx, partner)?,
            None => None,
        };
        let (product, unit, quantity) = wanted(tx, *id)?;
        let want = pricelist::Want {
            product,
            quantity,
            unit,
            date: tx.today(),
            options: Vec::new(),
        };
        let found = pricelist::price(tx, list, &want)?;
        tx.assign("test.line", *id, "price", found.price)?;
    }
    Ok(())
}

fn buying_price(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let (product, unit, quantity) = wanted(tx, *id)?;
        let want = vendor::Want {
            vendor: tx.link("test.line", *id, "partner_id")?,
            product,
            quantity,
            unit,
            date: tx.today(),
        };
        let price = vendor::choose(tx, &want)?.map(|found| found.price);
        tx.assign("test.line", *id, "cost", price)?;
    }
    Ok(())
}

fn in_won(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let dollar = tx.sudo(|tx| tx.find("res.currency", field("name").eq("USD")))?;
    let (dollar, today) = (dollar.unwrap_or(0), tx.today());
    let won = currency::of_company(tx)?;
    for id in ids {
        // Only some tests have rates.
        let one = currency::convert(tx, Dec::ONE, dollar, won, today);
        tx.assign("test.line", *id, "won", one.unwrap_or(Dec::ZERO))?;
    }
    Ok(())
}

fn dozens(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let piece = tx.sudo(|tx| tx.find(unit::MODEL, field("name").eq("개")))?;
    let dozen = tx.sudo(|tx| tx.find(unit::MODEL, field("name").eq("다스")))?;
    for id in ids {
        let quantity = tx.dec("test.line", *id, "quantity")?;
        let (piece, dozen) = (piece.unwrap_or(0), dozen.unwrap_or(0));
        let dozens = unit::convert(tx, quantity, piece, dozen, Round::Up)?;
        tx.assign("test.line", *id, "dozens", dozens)?;
    }
    Ok(())
}

#[test]
fn a_line_computes_its_prices_in_fields() -> Res<()> {
    let mut db = with(module)?;
    db.run(&Ctx::system(), |tx| {
        demo::load(tx)?;
        let line = |tx: &mut Tx, product: &str, partner: &str, quantity: i32| -> Res<[Dec; 4]> {
            let vals = vals! {
                "product_id" => demo::product(tx, product)?,
                "partner_id" => demo::partner(tx, partner)?,
                "quantity" => quantity,
            };
            let line = tx.create("test.line", vals)?;
            let mut found = [Dec::ZERO; 4];
            for (place, field) in ["price", "cost", "won", "dozens"].iter().enumerate() {
                found[place] = tx.dec("test.line", line, field)?;
            }
            Ok(found)
        };
        // 12 percent off from 50 reams on.
        let sold = line(tx, "PAP-A4-75", "DC01", 50)?;
        assert_eq!(sold, [dec("4580")?, dec("0")?, dec("1379")?, dec("5")?]);
        // A box of five costs 19,500 won.
        let bought = line(tx, "PAP-A4-75", "DV01", 5)?;
        assert_eq!(
            bought,
            [dec("5200")?, dec("3900")?, dec("1379")?, dec("1")?]
        );
        Ok(())
    })?;
    db.audit()
}
