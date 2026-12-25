use crate::setup::{dec, empty};
use app_base::partner::number::parse;
use app_base::{demo, pricelist, vendor};
use mbase::Res;
use mkernel::*;

#[test]
fn the_demo_is_a_whole_little_company() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), demo::load)?;
    // As at the next start.
    db.run(&Ctx::system(), demo::load)?;
    db.run(&Ctx::system(), |tx| {
        for (model, domain, at_least) in [
            ("res.partner", field("is_customer").eq(true), 10),
            ("res.partner", field("is_vendor").eq(true), 6),
            ("product.template", Domain::All, 30),
            ("product.supplierinfo", Domain::All, 30),
            ("product.pricelist", Domain::All, 4),
            ("res.users", Domain::All, 5),
        ] {
            let count = tx.count(model, domain)?;
            assert!(count >= at_least, "{model}: {count}");
            assert!(count < 50, "{model} was loaded twice: {count}");
        }
        assert_eq!(
            tx.count("product.product", field("template_id.name").eq("젤 볼펜"))?,
            5
        );
        Ok(())
    })?;
    db.audit()
}

#[test]
fn nobody_real_is_in_the_demo() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        demo::load(tx)?;
        for id in tx.search("res.partner", Domain::All)? {
            let number = tx.text("res.partner", id, "business_number")?;
            if tx.text("res.partner", id, "country_id.code")? == "KR" && !number.is_empty() {
                assert!(
                    number.starts_with("000-") && parse(&number).is_some(),
                    "{number}"
                );
            }
            for phone in ["phone", "mobile"] {
                let phone = tx.text("res.partner", id, phone)?;
                assert!(phone.is_empty() || phone.contains("-0000-"), "{phone}");
            }
            let mail = tx.text("res.partner", id, "email")?;
            assert!(mail.is_empty() || mail.ends_with(".example"), "{mail}");
        }
        Ok(())
    })
}

#[test]
fn its_prices_can_be_asked_for() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        demo::load(tx)?;
        let paper = demo::product(tx, "PAP-A4-75")?;
        let ream = tx.link("product.product", paper, "unit_id")?.unwrap_or(0);
        for (code, quantity, expected) in [
            ("DC03", "50", "5200"),
            ("DC01", "1", "4840"),
            ("DC01", "50", "4580"),
            ("DC04", "50", "4442.6"),
        ] {
            let partner = demo::partner(tx, code)?;
            let list = pricelist::for_partner(tx, partner)?;
            let want = pricelist::Want {
                product: paper,
                quantity: dec(quantity)?,
                unit: ream,
                date: tx.today(),
                options: Vec::new(),
            };
            let found = pricelist::price(tx, list, &want)?;
            assert_eq!(found.price, dec(expected)?, "{code} buys {quantity}");
        }
        let want = vendor::Want {
            vendor: None,
            product: paper,
            quantity: dec("200")?,
            unit: ream,
            date: tx.today(),
        };
        let found = vendor::choose(tx, &want)?.map(|it| (it.vendor, it.price));
        assert_eq!(found, Some((demo::partner(tx, "DV01")?, dec("3640")?)));
        Ok(())
    })
}
