use crate::setup::{dec, empty, product, refusal, unit, user};
use mbase::{Error, Res};
use mkernel::*;

#[test]
fn one_record_is_enough_for_a_plain_product() -> Res<()> {
    let mut db = empty()?;
    let cup = db.run(&Ctx::system(), |tx| product(tx, "머그컵", "7000"))?;
    db.run(&Ctx::system(), |tx| {
        let template = tx.link("product.product", cup, "template_id")?.unwrap_or(0);
        assert_eq!(
            tx.links("product.template", template, "variant_ids")?,
            [cup]
        );
        assert_eq!(tx.label("product.product", cup)?, "[P00001] 머그컵");
        assert_eq!(tx.dec("product.product", cup, "price")?, dec("7000")?);
        // Both ways lead to the same value.
        tx.set("product.product", cup, "name", "큰 머그컵")?;
        assert_eq!(tx.text("product.template", template, "name")?, "큰 머그컵");
        tx.set("product.template", template, "list_price", 8000)?;
        assert_eq!(tx.dec("product.product", cup, "price")?, dec("8000")?);
        Ok(())
    })?;
    db.run(&Ctx::system(), |tx| tx.delete("product.product", &[cup]))?;
    db.run(&Ctx::system(), |tx| {
        assert_eq!(tx.count("product.template", Domain::All)?, 0);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_barcode_belongs_to_one_product() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        for name in ["머그컵", "접시"] {
            let id = product(tx, name, "1000")?;
            assert!(tx.text("product.product", id, "barcode")?.is_empty());
        }
        let cup = product(tx, "컵", "1000")?;
        tx.set("product.product", cup, "barcode", "0000000000017")?;
        // Even if it isn't sold any more: old goods still carry it.
        tx.set("product.product", cup, "active", false)
    })?;
    let twice = db.run(&Ctx::system(), |tx| {
        let other = product(tx, "잔", "1000")?;
        tx.set("product.product", other, "barcode", "0000000000017")
    });
    assert!(refusal(twice).contains("바코드"));
    db.audit()
}

#[test]
fn a_second_product_with_the_same_code_is_only_pointed_out() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let first = product(tx, "머그컵", "1000")?;
        let second = product(tx, "접시", "1000")?;
        for id in [first, second] {
            tx.set("product.product", id, "code", "A-1")?;
        }
        assert!(tx.flag("product.product", first, "has_same_code")?);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_service_is_not_counted() -> Res<()> {
    let mut db = empty()?;
    let work = db.run(&Ctx::system(), |tx| {
        let work = product(tx, "설치", "50000")?;
        assert!(tx.flag("product.product", work, "is_stocked")?);
        tx.set("product.product", work, "type", "service")?;
        assert!(!tx.flag("product.product", work, "is_stocked")?);
        Ok(work)
    })?;
    let counted = db.run(&Ctx::system(), |tx| {
        tx.set("product.product", work, "is_stocked", true)
    });
    assert!(refusal(counted).starts_with("'재고 관리'"));
    Ok(())
}

#[test]
fn a_cost_is_never_negative() -> Res<()> {
    let mut db = empty()?;
    let negative = db.run(&Ctx::system(), |tx| {
        let cup = product(tx, "머그컵", "1000")?;
        tx.set("product.product", cup, "cost", -1)
    });
    assert!(refusal(negative).contains("원가"));
    Ok(())
}

#[test]
fn a_copy_is_a_product_of_its_own() -> Res<()> {
    let mut db = empty()?;
    let (cup, copy) = db.run(&Ctx::system(), |tx| {
        let cup = product(tx, "머그컵", "7000")?;
        tx.set("product.product", cup, "barcode", "0000000000017")?;
        let copy = tx.copy("product.product", cup, vals! {})?;
        Ok((cup, copy))
    })?;
    db.run(&Ctx::system(), |tx| {
        let first = tx.link("product.product", cup, "template_id")?;
        assert_ne!(first, tx.link("product.product", copy, "template_id")?);
        assert_eq!(tx.dec("product.product", copy, "list_price")?, dec("7000")?);
        assert!(tx.text("product.product", copy, "barcode")?.is_empty());
        assert_eq!(tx.text("product.product", copy, "code")?, "P00002");
        Ok(())
    })?;
    db.audit()
}

#[test]
fn staff_read_products_and_managers_change_them() -> Res<()> {
    let mut db = empty()?;
    let (cup, reader, manager) = db.run(&Ctx::system(), |tx| {
        Ok((
            product(tx, "머그컵", "1000")?,
            user(tx, "reader", &["base.user"])?,
            user(tx, "manager", &["base.product_manager"])?,
        ))
    })?;
    db.run(&Ctx::user(reader), |tx| tx.label("product.product", cup))?;
    let raise = |tx: &mut Tx| tx.set("product.product", cup, "list_price", 2000);
    let refused = db.run(&Ctx::user(reader), raise);
    assert!(matches!(refused, Err(Error::Access(_))), "{refused:?}");
    db.run(&Ctx::user(manager), raise)?;
    db.run(&Ctx::user(manager), |tx| product(tx, "접시", "1000"))?;
    db.audit()
}

#[test]
fn a_product_of_another_company_is_not_there() -> Res<()> {
    let mut db = empty()?;
    let (cup, reader) = db.run(&Ctx::system(), |tx| {
        let there = tx.create("res.company", vals! { "name" => "다른 회사" })?;
        let vals = vals! { "name" => "머그컵", "company_id" => there };
        let cup = tx.create("product.product", vals)?;
        Ok((cup, user(tx, "reader", &["base.user"])?))
    })?;
    db.run(&Ctx::user(reader), |tx| {
        assert_eq!(tx.count("product.product", Domain::All)?, 0);
        assert!(!tx.may_record("product.product", cup, Access::Read)?);
        Ok(())
    })
}

#[test]
fn a_category_knows_the_way_to_the_top() -> Res<()> {
    let mut db = empty()?;
    let (goods, paper) = db.run(&Ctx::system(), |tx| {
        let goods = tx.xid("base.category/goods")?;
        let office = tx.create(
            "product.category",
            vals! { "name" => "사무용품", "parent_id" => goods },
        )?;
        let paper = tx.create(
            "product.category",
            vals! { "name" => "종이", "parent_id" => office },
        )?;
        assert_eq!(
            tx.label("product.category", paper)?,
            "상품 / 사무용품 / 종이"
        );
        assert_eq!(
            app_base::product::category_path(tx, paper)?,
            [paper, office, goods]
        );
        tx.set("product.category", office, "name", "문구")?;
        assert_eq!(tx.label("product.category", paper)?, "상품 / 문구 / 종이");
        Ok((goods, paper))
    })?;
    let ring = db.run(&Ctx::system(), |tx| {
        tx.set("product.category", goods, "parent_id", paper)
    });
    assert!(refusal(ring).contains("상위 분류"));
    db.audit()
}

#[test]
fn the_unit_of_a_product_must_fit_its_vendor_prices() -> Res<()> {
    let mut db = empty()?;
    let rice = db.run(&Ctx::system(), |tx| {
        let vals = vals! { "name" => "쌀", "unit_id" => unit(tx, "kg")? };
        let rice = tx.create("product.product", vals)?;
        let vendor = tx.create("res.partner", vals! { "name" => "가상곡물" })?;
        let template = tx.link("product.product", rice, "template_id")?;
        let vals = vals! { "partner_id" => vendor, "template_id" => template, "price" => 2500 };
        tx.create("product.supplierinfo", vals)?;
        Ok(rice)
    })?;
    let changed = db.run(&Ctx::system(), |tx| {
        let piece = unit(tx, "piece")?;
        tx.set("product.product", rice, "unit_id", piece)
    });
    assert!(refusal(changed).contains("단위"));
    db.audit()
}
