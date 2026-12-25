//! What a tax puts into the ledger, and who gets which tax.

use crate::setup::*;
use app_account::entry::{self, Kind, LINE, MODEL};
use app_account::{settings, tax as taxes};
use mbase::{Dec, Res};
use mkernel::*;

/// An item with these taxes.
fn taxed(price: &str, taxes: Vec<i64>) -> Vals {
    item("물건", "1", price).set("tax_ids", taxes)
}

fn amounts(tx: &mut Tx, id: i64) -> Res<[Dec; 3]> {
    Ok([
        tx.dec(MODEL, id, "untaxed")?,
        tx.dec(MODEL, id, "tax")?,
        tx.dec(MODEL, id, "total")?,
    ])
}

fn sold(tx: &mut Tx, partner: i64, items: Vec<Vals>) -> Res<i64> {
    let id = draft(tx, Kind::SaleInvoice, partner, "2026-11-01", items)?;
    entry::post(tx, &[id])?;
    Ok(id)
}

#[test]
fn a_price_with_the_tax_in_it_stays_the_total() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let included = tax(tx, "sale_included")?;
        let id = sold(tx, partner, vec![taxed("10000", vec![included])])?;
        assert_eq!(amounts(tx, id)?, [dec("9091"), dec("909"), dec("10000")]);
        let wanted = [
            ("4010", "0", "9091"),
            ("2050", "0", "909"),
            ("1110", "10000", "0"),
        ];
        assert_eq!(ledger(tx, id)?, lines(&wanted));
        Ok(())
    })
}

/// The VAT return wants to know what was sold without tax, so there is a base where there is no amount.
#[test]
fn sales_without_tax_leave_their_base() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let (zero, exempt) = (tax(tx, "sale_zero")?, tax(tx, "sale_exempt")?);
        let items = vec![taxed("7000", vec![zero]), taxed("300", vec![exempt])];
        let id = sold(tx, partner, items)?;
        assert_eq!(amounts(tx, id)?, [dec("7300"), Dec::ZERO, dec("7300")]);
        let mut bases = Vec::new();
        for line in tx.links(MODEL, id, "line_ids")? {
            if let Some(tax) = tx.link(LINE, line, "tax_id")? {
                bases.push((tax, tx.dec(LINE, line, "tax_base")?.abs()?));
            }
        }
        assert_eq!(bases, [(zero, dec("7000")), (exempt, dec("300"))]);
        Ok(())
    })
}

#[test]
fn a_bundle_writes_one_line_for_each_of_its_taxes() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let kept = account(tx, "2040")?;
        let mut made = |name: &str, kind: &str, amount: &str, account: i64| {
            let vals = vals! {
                "name" => name, "use" => "sale", "kind" => kind, "amount" => dec(amount),
                "account_id" => account, "vat" => "none",
            };
            tx.create(taxes::MODEL, vals)
        };
        let part = made("지역 분담금 3%", "percent", "3", kept)?;
        let each = made("재활용 분담금", "fixed", "25", kept)?;
        let bundle = tx.create(
            taxes::MODEL,
            vals! { "name" => "분담금", "use" => "sale", "kind" => "group", "member_ids" => vec![part, each] },
        )?;
        let standard = tax(tx, "sale_standard")?;
        let items = vec![item("물건", "4", "1000").set("tax_ids", vec![standard, bundle])];
        let id = sold(tx, partner, items)?;
        assert_eq!(amounts(tx, id)?, [dec("4000"), dec("620"), dec("4620")]);
        let mut found = Vec::new();
        for line in tx.links(MODEL, id, "line_ids")? {
            if tx.text(LINE, line, "kind")? == "tax" {
                let tax = tx.link(LINE, line, "tax_id")?;
                found.push((tax, tx.dec(LINE, line, "credit")?));
            }
        }
        found.sort();
        let mut wanted = [
            (Some(standard), dec("400")),
            (Some(part), dec("120")),
            (Some(each), dec("100")),
        ];
        wanted.sort();
        assert_eq!(found, wanted);
        // A part of a used bundle is used as well.
        let result = tx.attempt(|tx| tx.set(taxes::MODEL, part, "amount", dec("4")));
        assert!(refusal(result).contains("SI/2026/00001"));
        Ok(())
    })
}

#[test]
fn the_company_says_where_the_tax_is_rounded() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let items = || {
            let mut items = Vec::new();
            for _ in 0..3 {
                items.push(item("물건", "1", "105"));
            }
            items
        };
        let once = sold(tx, partner, items())?;
        assert_eq!(tx.dec(MODEL, once, "tax")?, dec("32"));
        let company = tx.company().unwrap();
        let own = settings::of(tx, company)?;
        tx.set(settings::MODEL, own, "tax_rounding", "line")?;
        let each = sold(tx, partner, items())?;
        assert_eq!(tx.dec(MODEL, each, "tax")?, dec("33"));
        // What was posted before stays as it was.
        assert_eq!(tx.dec(MODEL, once, "tax")?, dec("32"));
        Ok(())
    })
}

#[test]
fn the_partner_decides_before_the_product_and_the_product_before_the_company() -> Res<()> {
    run(|tx| {
        let company = tx.company().unwrap();
        let buyer = partner(tx, "가온상사")?;
        let book = tx.create("product.product", vals! { "name" => "공책" })?;
        let usual = |tx: &mut Tx| taxes::usual(tx, "sale", company, Some(book), Some(buyer));
        let standard = tax(tx, "sale_standard")?;
        assert_eq!(usual(tx)?, [standard]);
        let exempt = tax(tx, "sale_exempt")?;
        tx.set("product.product", book, "sale_tax_ids", vec![exempt])?;
        assert_eq!(usual(tx)?, [exempt]);
        let zero = tax(tx, "sale_zero")?;
        tx.set("res.partner", buyer, "sale_tax_ids", vec![zero])?;
        assert_eq!(usual(tx)?, [zero]);
        // One that is no longer used is not proposed.
        tx.set(taxes::MODEL, zero, "active", false)?;
        assert_eq!(usual(tx)?, [exempt]);
        let items = vec![vals! { "product_id" => book, "quantity" => dec("2") }];
        let id = draft(tx, Kind::SaleInvoice, buyer, "2026-11-01", items)?;
        let item = tx.links(MODEL, id, "item_ids")?[0];
        assert_eq!(tx.links(LINE, item, "tax_ids")?, [exempt]);
        Ok(())
    })
}

/// Exports are free of tax, and that on imports is paid at the customs and not to the vendor.
#[test]
fn trade_with_other_countries_has_taxes_of_its_own() -> Res<()> {
    run(|tx| {
        let company = tx.company().unwrap();
        let korea = tx.xid("base.country/KR")?;
        tx.set("res.company", company, "country_id", korea)?;
        let shop = partner(tx, "Papercrane")?;
        let book = tx.create("product.product", vals! { "name" => "공책" })?;
        let own = vec![tax(tx, "purchase_included")?];
        tx.set("product.product", book, "purchase_tax_ids", own)?;
        for (country, sale, purchase) in [
            ("KR", Some("sale_standard"), Some("purchase_included")),
            ("US", Some("sale_zero"), None),
        ] {
            let country = tx.xid(&format!("base.country/{country}"))?;
            tx.set("res.partner", shop, "country_id", country)?;
            for (kind, wanted) in [("sale", sale), ("purchase", purchase)] {
                let mut taxes = Vec::new();
                if let Some(wanted) = wanted {
                    taxes.push(tax(tx, wanted)?);
                }
                let found = taxes::usual(tx, kind, company, Some(book), Some(shop))?;
                assert_eq!(found, taxes, "{kind}");
                let kind = match kind {
                    "sale" => Kind::SaleInvoice,
                    _ => Kind::PurchaseBill,
                };
                let items = vec![vals! { "product_id" => book }];
                let id = draft(tx, kind, shop, "2026-11-01", items)?;
                let item = tx.links(MODEL, id, "item_ids")?[0];
                assert_eq!(tx.links(LINE, item, "tax_ids")?, taxes, "{kind:?}");
            }
        }
        // What was agreed with one of them still comes first.
        let exempt = tax(tx, "sale_exempt")?;
        tx.set("res.partner", shop, "sale_tax_ids", vec![exempt])?;
        assert_eq!(
            taxes::usual(tx, "sale", company, None, Some(shop))?,
            [exempt]
        );
        Ok(())
    })
}

/// What somebody chose by hand was meant for the partner before, also if the next one belongs to the same company.
#[test]
fn another_partner_brings_the_usual_taxes_again() -> Res<()> {
    run(|tx| {
        let company = partner(tx, "가온상사")?;
        let contact = vals! { "name" => "차가온", "type" => "contact", "parent_id" => company };
        let contact = tx.create("res.partner", contact)?;
        let id = draft(
            tx,
            Kind::SaleInvoice,
            company,
            "2026-11-01",
            vec![item("책상", "1", "9")],
        )?;
        let item = tx.links(MODEL, id, "item_ids")?[0];
        let (zero, standard) = (tax(tx, "sale_zero")?, tax(tx, "sale_standard")?);
        tx.set(LINE, item, "tax_ids", vec![zero])?;
        assert_eq!(tx.links(LINE, item, "tax_ids")?, [zero]);
        tx.set(MODEL, id, "partner_id", contact)?;
        assert_eq!(tx.links(LINE, item, "tax_ids")?, [standard]);
        Ok(())
    })
}

#[test]
fn a_tax_that_makes_no_sense_is_refused() -> Res<()> {
    run(|tx| {
        let owed = account(tx, "2050")?;
        let bought = tax(tx, "purchase_standard")?;
        let make = |tx: &mut Tx, vals: Vals| {
            let vals = vals.set("name", "이상한 세금").set("use", "sale");
            refusal(tx.attempt(|tx| tx.create(taxes::MODEL, vals)))
        };
        let words = make(tx, vals! { "amount" => dec("10") });
        assert!(words.contains("세금 계정"), "{words}");
        let words = make(tx, vals! { "amount" => dec("100"), "account_id" => owed });
        assert!(words.contains("100%"), "{words}");
        let words = make(tx, vals! { "amount" => dec("-1"), "account_id" => owed });
        assert!(words.contains("0 이상"), "{words}");
        let words = make(tx, vals! { "kind" => "group" });
        assert!(words.contains("묶인 세금"), "{words}");
        let words = make(
            tx,
            vals! { "kind" => "group", "member_ids" => vec![bought] },
        );
        assert!(words.contains("묶인 세금"), "{words}");
        Ok(())
    })
}
