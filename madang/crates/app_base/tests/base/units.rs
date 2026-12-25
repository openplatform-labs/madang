use crate::setup::{dec, empty, refusal, unit};
use app_base::unit::{convert, convert_price, is_same_kind};
use mbase::{Res, Round};
use mkernel::*;

#[test]
fn quantities_convert_through_the_base_unit() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        for (quantity, from, to, mode, expected) in [
            ("3", "dozen", "piece", Round::HalfUp, "36"),
            ("13", "piece", "dozen", Round::Up, "2"),
            ("13", "piece", "dozen", Round::Down, "1"),
            ("1500", "g", "kg", Round::HalfUp, "1.5"),
            ("2.5", "t", "g", Round::HalfUp, "2500000"),
            ("50", "minute", "hour", Round::HalfUp, "0.83"),
            ("1.5", "day", "minute", Round::HalfUp, "720"),
            ("-1", "dozen", "piece", Round::Up, "-12"),
        ] {
            let (from_id, to_id) = (unit(tx, from)?, unit(tx, to)?);
            let found = convert(tx, dec(quantity)?, from_id, to_id, mode)?;
            assert_eq!(found, dec(expected)?, "{quantity} {from} in {to}");
        }
        Ok(())
    })
}

#[test]
fn an_amount_stays_the_same_in_every_unit() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        for (quantity, price, from, to) in [
            ("5", "1200", "dozen", "piece"),
            ("2", "4.5", "t", "kg"),
            ("3", "90000", "day", "minute"),
        ] {
            let (from, to) = (unit(tx, from)?, unit(tx, to)?);
            let (quantity, price) = (dec(quantity)?, dec(price)?);
            let other_quantity = convert(tx, quantity, from, to, Round::HalfUp)?;
            let other_price = convert_price(tx, price, from, to)?;
            assert_eq!(quantity.mul(price)?, other_quantity.mul(other_price)?);
        }
        Ok(())
    })
}

#[test]
fn units_of_different_kinds_do_not_convert() -> Res<()> {
    let mut db = empty()?;
    let mixed = db.run(&Ctx::system(), |tx| {
        let (piece, kilogram) = (unit(tx, "piece")?, unit(tx, "kg")?);
        assert!(!is_same_kind(tx, piece, kilogram)?);
        convert(tx, dec("1")?, piece, kilogram, Round::HalfUp)
    });
    assert!(refusal(mixed).contains("다른 종류"));
    Ok(())
}

#[test]
fn a_unit_has_one_positive_ratio_to_a_base_unit() -> Res<()> {
    let mut db = empty()?;
    let (piece, dozen) = db.run(&Ctx::system(), |tx| {
        Ok((unit(tx, "piece")?, unit(tx, "dozen")?))
    })?;
    for (vals, reason) in [
        (vals! { "root_id" => piece, "size" => 0 }, "0보다"),
        (vals! { "root_id" => piece, "size" => -12 }, "0보다"),
        (vals! { "root_id" => piece, "per" => 0 }, "0보다"),
        (vals! { "step" => 0 }, "0보다"),
        (vals! { "root_id" => dozen, "size" => 12 }, "기준 단위"),
        (vals! { "size" => 12 }, "기준 단위"),
    ] {
        let made = db.run(&Ctx::system(), |tx| {
            tx.create("uom.uom", vals.set("name", "이상한 단위"))
        });
        assert!(refusal(made).contains(reason), "{reason}");
    }
    // A base unit that gets a base itself would leave its own units hanging.
    let moved = db.run(&Ctx::system(), |tx| {
        let kilogram = unit(tx, "kg")?;
        tx.set("uom.uom", piece, "root_id", kilogram)
    });
    assert!(refusal(moved).contains("바꿀 수 없습니다"));
    let resized = db.run(&Ctx::system(), |tx| tx.set("uom.uom", dozen, "size", 10));
    assert!(refusal(resized).contains("바꿀 수 없습니다"));
    db.audit()
}

#[test]
fn an_archived_unit_frees_its_name() -> Res<()> {
    let mut db = empty()?;
    let box_of = |size: i32| vals! { "name" => "박스(한 상자)", "size" => size };
    let old = db.run(&Ctx::system(), |tx| {
        let piece = unit(tx, "piece")?;
        tx.create("uom.uom", box_of(12).set("root_id", piece))
    })?;
    let twice = db.run(&Ctx::system(), |tx| {
        let piece = unit(tx, "piece")?;
        tx.create("uom.uom", box_of(24).set("root_id", piece))
    });
    assert!(refusal(twice).contains("이미 있습니다"));
    db.run(&Ctx::system(), |tx| {
        tx.set("uom.uom", old, "active", false)?;
        let piece = unit(tx, "piece")?;
        tx.create("uom.uom", box_of(24).set("root_id", piece))
    })?;
    db.audit()
}

#[test]
fn a_field_can_ask_for_units_that_convert() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let vals = vals! { "name" => "쌀", "unit_id" => unit(tx, "g")? };
        let rice = tx.create("product.product", vals)?;
        let template = tx.link("product.product", rice, "template_id")?;
        let partner = tx.create("res.partner", vals! { "name" => "가상곡물" })?;
        let vals = vals! { "partner_id" => partner, "template_id" => template };
        let price = tx.create("product.supplierinfo", vals)?;
        let own = tx.text("product.supplierinfo", price, "unit_id.name")?;
        assert_eq!(own, "g");
        for (key, fits) in [
            ("g", true),
            ("kg", true),
            ("t", true),
            ("l", false),
            ("piece", false),
        ] {
            let other = unit(tx, key)?;
            let set = tx.attempt(|tx| tx.set("product.supplierinfo", price, "unit_id", other));
            assert_eq!(set.is_ok(), fits, "{key}");
        }
        Ok(())
    })?;
    db.audit()
}
