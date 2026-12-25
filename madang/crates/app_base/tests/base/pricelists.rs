use crate::setup::{
    attribute, child, currency, day, dec, empty, offer, partner, product, rate, refusal, unit,
};
use app_base::pricelist::{Want, currency_of, for_partner, price};
use mbase::{Dec, Res};
use mkernel::*;

fn list(tx: &mut Tx, name: &str, code: &str) -> Res<i64> {
    let vals = vals! { "name" => name, "currency_id" => currency(tx, code)? };
    tx.create("product.pricelist", vals)
}

fn rule(tx: &mut Tx, list: i64, vals: Vals) -> Res<i64> {
    tx.create("product.pricelist.item", vals.set("pricelist_id", list))
}

fn want(tx: &mut Tx, product: i64, quantity: &str) -> Res<Want> {
    let unit = tx.link("product.product", product, "unit_id")?;
    Ok(Want {
        product,
        quantity: dec(quantity)?,
        unit: unit.unwrap_or(0),
        date: tx.today(),
        options: Vec::new(),
    })
}

fn costs(tx: &mut Tx, list: i64, product: i64, quantity: &str) -> Res<Dec> {
    let want = want(tx, product, quantity)?;
    Ok(price(tx, Some(list), &want)?.price)
}

#[test]
fn the_narrowest_rule_wins_and_then_the_largest_quantity() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let goods = tx.xid("base.category/goods")?;
        let vals = vals! { "name" => "종이", "parent_id" => goods };
        let paper = tx.create("product.category", vals)?;
        let note = product(tx, "공책", "1000")?;
        tx.set("product.product", note, "category_id", paper)?;
        let list = list(tx, "도매", "KRW")?;
        assert_eq!(costs(tx, list, note, "1")?, dec("1000")?);

        let template = tx.link("product.product", note, "template_id")?;
        let fixed = |price: i32| vals! { "price" => price };
        rule(tx, list, fixed(900))?;
        assert_eq!(costs(tx, list, note, "1")?, dec("900")?);
        rule(
            tx,
            list,
            fixed(800)
                .set("scope", "category")
                .set("category_id", paper),
        )?;
        assert_eq!(costs(tx, list, note, "1")?, dec("800")?);
        // A higher category with a minimum quantity comes before a lower one without.
        let bulk = fixed(700)
            .set("scope", "category")
            .set("category_id", goods);
        rule(tx, list, bulk.set("min_quantity", 10))?;
        assert_eq!(costs(tx, list, note, "9")?, dec("800")?);
        assert_eq!(costs(tx, list, note, "10")?, dec("700")?);
        rule(
            tx,
            list,
            fixed(600)
                .set("scope", "template")
                .set("template_id", template),
        )?;
        assert_eq!(costs(tx, list, note, "10")?, dec("600")?);
        rule(
            tx,
            list,
            fixed(500).set("scope", "product").set("product_id", note),
        )?;
        assert_eq!(costs(tx, list, note, "10")?, dec("500")?);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_rule_applies_on_its_days_only() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let note = product(tx, "공책", "1000")?;
        let list = list(tx, "연말", "KRW")?;
        let vals = vals! {
            "method" => "discount",
            "percent" => 30,
            "start" => day("2026-12-20")?,
            "end" => day("2026-12-31")?,
        };
        rule(tx, list, vals)?;
        for (date, expected) in [
            ("2026-12-19", "1000"),
            ("2026-12-20", "700"),
            ("2026-12-31", "700"),
            ("2027-01-01", "1000"),
        ] {
            let mut want = want(tx, note, "1")?;
            want.date = day(date)?;
            let found = price(tx, Some(list), &want)?;
            assert_eq!(found.price, dec(expected)?, "{date}");
        }
        Ok(())
    })
}

#[test]
fn a_price_stays_within_its_margins() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let list = list(tx, "차액", "KRW")?;
        for (cost, percent, expected) in [
            // 10% over the cost, but at least 100 and at most 1,000 more.
            ("500", 10, "600"),
            ("5000", 10, "5500"),
            ("50000", 10, "51000"),
        ] {
            let item = product(tx, "물건", "1")?;
            tx.set("product.product", item, "cost", dec(cost)?)?;
            let vals = vals! {
                "scope" => "product",
                "product_id" => item,
                "method" => "markup",
                "base" => "cost",
                "percent" => percent,
                "min_margin" => 100,
                "max_margin" => 1000,
            };
            rule(tx, list, vals)?;
            assert_eq!(costs(tx, list, item, "1")?, dec(expected)?);
        }
        Ok(())
    })
}

#[test]
fn a_list_can_build_on_another_one_but_not_on_itself() -> Res<()> {
    let mut db = empty()?;
    let (first, last) = db.run(&Ctx::system(), |tx| {
        let note = product(tx, "공책", "200")?;
        let first = list(tx, "도매", "KRW")?;
        rule(tx, first, vals! { "method" => "discount", "percent" => 10 })?;
        let on = |list: i64| {
            vals! {
                "method" => "markup",
                "percent" => 5,
                "base" => "pricelist",
                "base_pricelist_id" => list,
            }
        };
        let second = list(tx, "소매", "KRW")?;
        rule(tx, second, on(first))?;
        let last = list(tx, "특판", "KRW")?;
        rule(tx, last, on(second))?;
        assert_eq!(costs(tx, second, note, "1")?, dec("189")?);
        assert_eq!(costs(tx, last, note, "1")?, dec("198.45")?);
        Ok((first, last))
    })?;
    for target in [first, last] {
        let ring = db.run(&Ctx::system(), |tx| {
            let vals = vals! {
                "method" => "discount",
                "base" => "pricelist",
                "base_pricelist_id" => target,
            };
            rule(tx, first, vals)
        });
        assert!(refusal(ring).contains("자기 자신"));
    }
    let gone = db.run(&Ctx::system(), |tx| {
        tx.delete("product.pricelist", &[first])
    });
    assert!(refusal(gone).contains("삭제할 수 없습니다"));
    db.audit()
}

#[test]
fn a_foreign_list_loses_no_digits() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        rate(tx, "USD", "2026-12-01", "1380")?;
        let abroad = list(tx, "수출", "USD")?;
        for (won, dollars) in [
            // 12,345 / 1,380 = 8.945652..
            ("12345", "8.945652"),
            ("1380", "1"),
            ("1000", "0.724638"),
            ("9999999", "7246.376087"),
        ] {
            let item = product(tx, "물건", won)?;
            let found = costs(tx, abroad, item, "1")?;
            let far = found.sub(dec(dollars)?)?.abs()?;
            assert!(far <= dec("0.000002")?, "{won}: {found}");
        }
        assert_eq!(currency_of(tx, Some(abroad))?, currency(tx, "USD")?);
        assert_eq!(currency_of(tx, None)?, currency(tx, "KRW")?);
        // A fixed price is in dollars already.
        let item = product(tx, "물건", "12345")?;
        rule(tx, abroad, vals! { "price" => dec("9.5")? })?;
        assert_eq!(costs(tx, abroad, item, "1")?, dec("9.5")?);
        Ok(())
    })
}

#[test]
fn a_dozen_costs_twelve_times_as_much() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let pencil = product(tx, "연필", "500")?;
        let list = list(tx, "도매", "KRW")?;
        let dozen = unit(tx, "dozen")?;
        let vals = vals! { "price" => 400, "min_quantity" => 2, "unit_id" => dozen };
        rule(tx, list, vals)?;
        for (quantity, expected) in [("1", "6000"), ("2", "4800")] {
            let mut want = want(tx, pencil, quantity)?;
            want.unit = dozen;
            assert_eq!(price(tx, Some(list), &want)?.price, dec(expected)?);
        }
        assert_eq!(costs(tx, list, pencil, "24")?, dec("500")?);
        Ok(())
    })
}

#[test]
fn without_a_list_the_selling_price_counts_with_all_options() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let cup = product(tx, "머그컵", "7000")?;
        let vals = vals! { "name" => "인쇄", "makes_variants" => false };
        let print = tx.create("product.attribute", vals)?;
        let vals = vals! { "attribute_id" => print, "name" => "로고", "extra" => 3000 };
        let logo = tx.create("product.attribute.value", vals)?;
        let shared = tx.link("product.product", cup, "template_id")?.unwrap_or(0);
        let mut want = want(tx, cup, "1")?;
        assert_eq!(price(tx, None, &want)?.price, dec("7000")?);
        want.options = offer(tx, shared, &[logo])?;
        assert_eq!(price(tx, None, &want)?.price, dec("10000")?);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_fixed_price_for_all_options_still_adds_what_one_costs_extra() -> Res<()> {
    let mut db = empty()?;
    let shared = db.run(&Ctx::system(), |tx| {
        let cup = product(tx, "머그컵", "7000")?;
        let shared = tx.link("product.product", cup, "template_id")?.unwrap_or(0);
        let sizes = attribute(tx, "크기", &["작음", "큼"])?;
        let sizes = offer(tx, shared, &sizes)?;
        tx.set(
            "product.option",
            sizes.last().copied().unwrap_or(0),
            "extra",
            500,
        )?;
        Ok(shared)
    })?;
    db.run(&Ctx::system(), |tx| {
        let list = list(tx, "도매", "KRW")?;
        rule(
            tx,
            list,
            vals! { "scope" => "template", "template_id" => shared, "price" => 6000 },
        )?;
        let mut found = Vec::new();
        for id in tx.search("product.product", field("template_id").eq(shared))? {
            found.push(costs(tx, list, id, "1")?);
        }
        assert_eq!(found, [dec("6000")?, dec("6500")?]);
        Ok(())
    })
}

#[test]
fn a_partner_buys_from_its_own_list_or_that_of_its_country() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let usual = tx.xid("base.pricelist")?;
        let japan = tx.xid("base.country/JP")?;
        let export = list(tx, "일본", "JPY")?;
        tx.set("product.pricelist", export, "country_ids", vec![japan])?;
        let special = list(tx, "특별", "KRW")?;
        let here = partner(tx, "가상상사")?;
        let there = partner(tx, "Kakuu KK")?;
        tx.set("res.partner", there, "country_id", japan)?;
        assert_eq!(
            for_partner(tx, here)?,
            Some(special),
            "the first in order without a country"
        );
        tx.set("product.pricelist", special, "sequence", 200)?;
        assert_eq!(for_partner(tx, here)?, Some(usual));
        assert_eq!(for_partner(tx, there)?, Some(export));
        tx.set("res.partner", here, "pricelist_id", special)?;
        let person = child(tx, here, "contact", "김모의")?;
        assert_eq!(for_partner(tx, person)?, Some(special));
        tx.set("product.pricelist", special, "active", false)?;
        assert_eq!(for_partner(tx, person)?, Some(usual));
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_rule_that_makes_no_sense_is_refused() -> Res<()> {
    let mut db = empty()?;
    let list = db.run(&Ctx::system(), |tx| list(tx, "도매", "KRW"))?;
    for (vals, reason) in [
        (vals! { "scope" => "category" }, "'분류'를 골라"),
        (vals! { "scope" => "template" }, "'상품'을 골라"),
        (vals! { "scope" => "product" }, "'상품'을 골라"),
        (vals! { "min_margin" => 100, "max_margin" => 50 }, "차액"),
        (vals! { "price" => -1 }, "고정가"),
        (
            vals! { "method" => "discount", "percent" => 101 },
            "100까지",
        ),
        (
            vals! { "method" => "markup", "base" => "pricelist" },
            "'기준 가격표'를 골라",
        ),
        (
            vals! { "start" => day("2026-12-31")?, "end" => day("2026-12-01")? },
            "종료일",
        ),
    ] {
        let made = db.run(&Ctx::system(), |tx| rule(tx, list, vals));
        assert!(refusal(made).contains(reason), "{reason}");
    }
    let two = db.run(&Ctx::system(), |tx| {
        let made = rule(tx, list, vals! { "price" => 900 })?;
        let note = product(tx, "공책", "1000")?;
        tx.set("product.pricelist.item", made, "product_id", note)
    });
    assert!(refusal(two).starts_with("'대상'"));
    Ok(())
}

#[test]
fn a_changed_mind_leaves_nothing_behind() -> Res<()> {
    let mut db = empty()?;
    let made = db.run(&Ctx::system(), |tx| {
        let note = product(tx, "공책", "1000")?;
        let list = list(tx, "도매", "KRW")?;
        rule(
            tx,
            list,
            vals! { "scope" => "product", "product_id" => note, "price" => 900 },
        )
    })?;
    db.run(&Ctx::system(), |tx| {
        tx.set("product.pricelist.item", made, "scope", "all")
    })?;
    db.run(&Ctx::system(), |tx| {
        assert_eq!(tx.link("product.pricelist.item", made, "product_id")?, None);
        assert_eq!(
            tx.text("product.pricelist.item", made, "summary")?,
            "고정가 900"
        );
        Ok(())
    })?;
    db.audit()
}

/// Each case is worked out by hand: the product, what the rule says, how much is ordered in which unit, and the price of
/// one of it.
#[test]
fn a_rule_gives_the_price_worked_out_by_hand() -> Res<()> {
    let mut db = empty()?;
    let less = |percent: i32| vals! { "method" => "discount", "percent" => percent };
    let cases: Vec<(&str, Vals, &str, &str, &str)> = vec![
        ("1000", less(5), "1", "piece", "950"),
        // 10,100 is more than 90 above 10,000.
        (
            "10000",
            less(0).set("surcharge", 100).set("max_margin", 90),
            "1",
            "piece",
            "10090",
        ),
        // 89.991 becomes 90 and then 89.99.
        (
            "99.99",
            less(10).set("round", 10).set("surcharge", dec("-0.01")?),
            "1",
            "piece",
            "89.99",
        ),
        // The price of what is ordered is rounded: 11.7 for one, 140.4 for twelve.
        ("13", less(10).set("round", 10), "1", "piece", "10"),
        ("13", less(10).set("round", 10), "1", "dozen", "140"),
        // Two dozen are 24 pieces.
        (
            "100",
            less(10).set("min_quantity", 24),
            "2",
            "dozen",
            "1080",
        ),
        (
            "100",
            less(10).set("min_quantity", 25),
            "2",
            "dozen",
            "1200",
        ),
    ];
    for (own, says, quantity, ordered_in, expected) in cases {
        db.run(&Ctx::system(), |tx| {
            let note = product(tx, "공책", own)?;
            let list = list(tx, "시험", "KRW")?;
            rule(tx, list, says)?;
            let mut want = want(tx, note, quantity)?;
            want.unit = unit(tx, ordered_in)?;
            let found = price(tx, Some(list), &want)?.price;
            assert_eq!(found, dec(expected)?, "{own} {quantity} {ordered_in}");
            Ok(())
        })?;
    }
    db.audit()
}

#[test]
fn a_rule_for_dozens_counts_dozens() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let note = product(tx, "공책", "100")?;
        let list = list(tx, "시험", "KRW")?;
        let dozen = unit(tx, "dozen")?;
        let says = vals! { "method" => "discount", "percent" => 50, "min_quantity" => 2 };
        rule(tx, list, says.set("unit_id", dozen))?;
        // As many pieces as two dozen aren't dozens.
        assert_eq!(costs(tx, list, note, "24")?, dec("100")?);
        for (quantity, expected) in [("1", "1200"), ("2", "600")] {
            let mut want = want(tx, note, quantity)?;
            want.unit = dozen;
            assert_eq!(price(tx, Some(list), &want)?.price, dec(expected)?);
        }
        Ok(())
    })
}

#[test]
fn goods_by_weight_have_a_price_for_every_weight() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let (ton, kilo) = (unit(tx, "t")?, unit(tx, "kg")?);
        let vals = vals! { "name" => "모래", "list_price" => 120, "unit_id" => ton };
        let sand = tx.create("product.product", vals)?;
        let list = list(tx, "시험", "KRW")?;
        let says = vals! { "price" => 90, "min_quantity" => 3 };
        rule(tx, list, says)?;
        for (kilos, expected) in [("2999", "0.12"), ("3000", "0.09"), ("3500", "0.09")] {
            let mut want = want(tx, sand, kilos)?;
            want.unit = kilo;
            assert_eq!(
                price(tx, Some(list), &want)?.price,
                dec(expected)?,
                "{kilos}"
            );
        }
        Ok(())
    })
}
