//! Prices, costs and rates that would bring the documents of others beyond what can be counted.

use crate::setup::*;
use mbase::{Error, Res};
use mkernel::*;

const TRILLION: &str = "1000000000000";

#[test]
fn figures_that_others_reckon_with_stay_below_a_trillion() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let product = tx.create("product.product", vals! { "name" => "금괴" })?;
        let template = tx.link("product.product", product, "template_id")?;
        let vendor = tx.create("res.partner", vals! { "name" => "가온상사" })?;
        let list = tx.find("product.pricelist", Domain::All)?;
        let dollar = tx.xid("base.currency/USD")?;
        let huge = dec(TRILLION)?;
        let most = dec("999999999999")?;
        for (model, vals, name, label) in [
            (
                "product.product",
                vals! { "name" => "은괴" },
                "list_price",
                "판매가",
            ),
            (
                "product.product",
                vals! { "name" => "동괴" },
                "cost",
                "원가",
            ),
            (
                "product.product",
                vals! { "name" => "철괴" },
                "weight",
                "무게(kg)",
            ),
            (
                "product.supplierinfo",
                vals! { "partner_id" => vendor, "template_id" => template },
                "price",
                "단가",
            ),
            (
                "product.pricelist.item",
                vals! { "pricelist_id" => list, "scope" => "all" },
                "price",
                "고정가",
            ),
            (
                "product.pricelist.item",
                vals! { "pricelist_id" => list, "scope" => "all", "method" => "markup" },
                "percent",
                "비율(%)",
            ),
            (
                "res.currency.rate",
                vals! { "currency_id" => dollar },
                "value",
                "환율",
            ),
        ] {
            let with = |figure| vals.clone().set(name, figure);
            let result = tx.attempt(|tx| tx.create(model, with(huge)));
            let Err(Error::Invalid(words)) = result else {
                panic!("{model} {name}: {result:?}");
            };
            assert!(words.contains(&format!("'{label}'")), "{words}");
            assert!(words.contains("너무 큽니다"), "{words}");
            tx.attempt(|tx| tx.create(model, with(most)))?;
        }
        Ok(())
    })?;
    db.audit()
}
