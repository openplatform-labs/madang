use crate::setup::{child, currency, day, dec, empty, partner, product, rate, refusal, unit};
use app_base::vendor::{Want, choose};
use mbase::Res;
use mkernel::*;

struct Shop {
    note: i64,
    first: i64,
    second: i64,
}

fn price(tx: &mut Tx, shop: &Shop, vendor: i64, vals: Vals) -> Res<i64> {
    let template = tx.link("product.product", shop.note, "template_id")?;
    let vals = vals.set("partner_id", vendor).set("template_id", template);
    tx.create("product.supplierinfo", vals)
}

fn shop(tx: &mut Tx) -> Res<Shop> {
    Ok(Shop {
        note: product(tx, "공책", "1000")?,
        first: partner(tx, "가상제지")?,
        second: partner(tx, "모의문구")?,
    })
}

fn ask(tx: &mut Tx, shop: &Shop, vendor: Option<i64>, quantity: &str) -> Res<Want> {
    Ok(Want {
        vendor,
        product: shop.note,
        quantity: dec(quantity)?,
        unit: unit(tx, "piece")?,
        date: tx.today(),
    })
}

#[test]
fn the_chosen_price_fits_the_quantity_and_the_day() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let shop = shop(tx)?;
        let small = price(tx, &shop, shop.first, vals! { "price" => 700 })?;
        let large = price(
            tx,
            &shop,
            shop.first,
            vals! { "price" => 600, "min_quantity" => 100 },
        )?;
        let old = vals! { "price" => 100, "end" => day("2026-12-23")? };
        price(tx, &shop, shop.first, old)?;
        let next = vals! { "price" => 100, "start" => day("2026-12-25")? };
        price(tx, &shop, shop.first, next)?;
        for (quantity, expected) in [("1", small), ("99", small), ("100", large)] {
            let want = ask(tx, &shop, None, quantity)?;
            let found = choose(tx, &want)?.map(|it| it.id);
            assert_eq!(found, Some(expected), "{quantity}");
        }
        Ok(())
    })?;
    db.audit()
}

#[test]
fn the_order_of_the_vendors_decides_and_not_the_price() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let shop = shop(tx)?;
        let first = vals! { "price" => 700, "sequence" => 1 };
        let first = price(tx, &shop, shop.first, first)?;
        let second = vals! { "price" => 500, "sequence" => 2 };
        let second = price(tx, &shop, shop.second, second)?;
        let anyone = ask(tx, &shop, None, "1")?;
        assert_eq!(choose(tx, &anyone)?.map(|it| it.id), Some(first));
        // Somebody at the vendor stands for the vendor.
        let seller = child(tx, shop.second, "contact", "박가상")?;
        let theirs = ask(tx, &shop, Some(seller), "1")?;
        assert_eq!(choose(tx, &theirs)?.map(|it| it.id), Some(second));
        let nobody = partner(tx, "남남상사")?;
        let none = ask(tx, &shop, Some(nobody), "1")?;
        assert_eq!(choose(tx, &none)?, None);
        tx.set("res.partner", shop.first, "active", false)?;
        assert_eq!(choose(tx, &anyone)?.map(|it| it.id), Some(second));
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_price_comes_in_the_unit_asked_for() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let shop = shop(tx)?;
        let vals = vals! {
            "unit_id" => unit(tx, "dozen")?,
            "price" => 6000,
            "discount" => 10,
            "min_quantity" => 2,
            "vendor_code" => "N-1",
        };
        price(tx, &shop, shop.first, vals)?;
        let few = ask(tx, &shop, None, "23")?;
        assert_eq!(choose(tx, &few)?, None);
        let enough = ask(tx, &shop, None, "24")?;
        let found = choose(tx, &enough)?;
        let found = found.map(|it| (it.price, it.discount, it.vendor_code));
        assert_eq!(found, Some((dec("500")?, dec("10")?, "N-1".to_string())));
        Ok(())
    })
}

#[test]
fn prices_in_several_currencies_are_compared_in_won() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let shop = shop(tx)?;
        let dollar = currency(tx, "USD")?;
        let abroad = vals! { "price" => dec("0.5")?, "currency_id" => dollar };
        let abroad = price(tx, &shop, shop.first, abroad)?;
        // As long as there is only one currency, no rate is needed.
        let want = ask(tx, &shop, None, "1")?;
        assert_eq!(choose(tx, &want)?.map(|it| it.id), Some(abroad));
        let here = price(tx, &shop, shop.first, vals! { "price" => 700 })?;
        let missing = tx.attempt(|tx| choose(tx, &want));
        assert!(refusal(missing).contains("USD 환율"));
        rate(tx, "USD", "2026-12-01", "1380")?;
        let found = choose(tx, &want)?;
        assert_eq!(found.map(|it| (it.id, it.currency)), Some((abroad, dollar)));
        rate(tx, "USD", "2026-12-02", "1500")?;
        assert_eq!(choose(tx, &want)?.map(|it| it.id), Some(here));
        Ok(())
    })
}

#[test]
fn a_price_that_makes_no_sense_is_refused() -> Res<()> {
    let mut db = empty()?;
    for (vals, reason) in [
        (vals! { "price" => -1 }, "단가"),
        (vals! { "min_quantity" => -1 }, "수량"),
        (vals! { "discount" => 101 }, "할인(%)"),
        (vals! { "delay_days" => -3 }, "납기"),
        (vals! { "delay_days" => 3651 }, "납기"),
        (
            vals! { "start" => day("2026-12-31")?, "end" => day("2026-12-01")? },
            "종료일",
        ),
    ] {
        let made = db.run(&Ctx::system(), |tx| {
            let shop = shop(tx)?;
            price(tx, &shop, shop.first, vals)
        });
        assert!(refusal(made).contains(reason), "{reason}");
    }
    db.audit()
}

#[test]
fn a_vendor_is_not_somebody_who_works_there() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let shop = shop(tx)?;
        let person = vals! { "name" => "박프리", "type" => "person" };
        let person = tx.create("res.partner", person)?;
        let single = price(tx, &shop, person, vals! { "price" => 900 })?;
        let below = [
            child(tx, shop.first, "contact", "김담당")?,
            child(tx, shop.first, "delivery", "가상 창고")?,
        ];
        for id in below {
            let made = tx.attempt(|tx| price(tx, &shop, id, vals! { "price" => 800 }));
            assert!(refusal(made).starts_with("'공급처'의 "));
            let changed = tx.attempt(|tx| tx.set("product.supplierinfo", single, "partner_id", id));
            assert!(refusal(changed).starts_with("'공급처'의 "));
        }
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_vendor_that_is_bought_by_another_company_keeps_its_prices() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let shop = shop(tx)?;
        let found = price(tx, &shop, shop.first, vals! { "price" => 700 })?;
        let vals = vals! { "parent_id" => shop.second, "type" => "other" };
        tx.write("res.partner", &[shop.first], vals)?;
        let want = ask(tx, &shop, Some(shop.second), "1")?;
        let choice = choose(tx, &want)?.map(|it| (it.id, it.vendor));
        assert_eq!(choice, Some((found, shop.second)));
        Ok(())
    })?;
    db.audit()
}
