use crate::setup::{attribute, dec, empty, offer, product, refusal};
use mbase::Res;
use mkernel::*;
use std::collections::BTreeSet;

fn template(tx: &mut Tx, name: &str) -> Res<i64> {
    let vals = vals! { "name" => name, "list_price" => 10000 };
    tx.create("product.template", vals)
}

/// The products in use, by their options.
fn on_offer(tx: &mut Tx, template: i64) -> Res<BTreeSet<String>> {
    let mut found = BTreeSet::new();
    let own = field("template_id").eq(template);
    for id in tx.search("product.product", own)? {
        found.insert(tx.text("product.product", id, "option_text")?);
    }
    Ok(found)
}

/// A shirt in two colors and three sizes, with the ids of the options.
fn shirt(db: &mut Db) -> Res<(i64, Vec<i64>, Vec<i64>)> {
    db.run(&Ctx::system(), |tx| {
        let colors = attribute(tx, "색", &["빨강", "파랑"])?;
        let sizes = attribute(tx, "크기", &["S", "M", "L"])?;
        let shirt = template(tx, "티셔츠")?;
        let colors = offer(tx, shirt, &colors)?;
        let sizes = offer(tx, shirt, &sizes)?;
        Ok((shirt, colors, sizes))
    })
}

#[test]
fn every_combination_is_a_product() -> Res<()> {
    let mut db = empty()?;
    let (shirt, _, _) = shirt(&mut db)?;
    db.run(&Ctx::system(), |tx| {
        let found = on_offer(tx, shirt)?;
        assert_eq!(found.len(), 6);
        assert!(found.contains("빨강, S"));
        Ok(())
    })?;
    db.audit()
}

#[test]
fn the_name_lists_the_options_in_the_order_of_the_attributes() -> Res<()> {
    let mut db = empty()?;
    let (shirt, _, _) = shirt(&mut db)?;
    db.run(&Ctx::system(), |tx| {
        let color = tx.find("product.attribute", field("name").eq("색"))?;
        // Until now the older attribute came first.
        tx.set("product.attribute", color.unwrap_or(0), "sequence", 20)?;
        assert!(on_offer(tx, shirt)?.contains("S, 빨강"));
        Ok(())
    })?;
    db.audit()
}

#[test]
fn an_excluded_pair_is_not_made() -> Res<()> {
    let mut db = empty()?;
    let (shirt, colors, sizes) = shirt(&mut db)?;
    let pair = db.run(&Ctx::system(), |tx| {
        let vals = vals! {
            "template_id" => shirt,
            "first_id" => colors.first().copied(),
            "second_id" => sizes.last().copied(),
        };
        tx.create("product.exclusion", vals)
    })?;
    db.run(&Ctx::system(), |tx| {
        let found = on_offer(tx, shirt)?;
        assert_eq!(found.len(), 5);
        assert!(!found.contains("빨강, L"));
        Ok(())
    })?;
    db.run(&Ctx::system(), |tx| tx.delete("product.exclusion", &[pair]))?;
    db.run(&Ctx::system(), |tx| {
        assert_eq!(on_offer(tx, shirt)?.len(), 6);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn at_least_one_product_has_to_remain() -> Res<()> {
    let mut db = empty()?;
    let none = db.run(&Ctx::system(), |tx| {
        let colors = attribute(tx, "색", &["빨강"])?;
        let sizes = attribute(tx, "크기", &["S"])?;
        let shirt = template(tx, "티셔츠")?;
        let red = offer(tx, shirt, &colors)?;
        let small = offer(tx, shirt, &sizes)?;
        let vals = vals! {
            "template_id" => shirt,
            "first_id" => red.first().copied(),
            "second_id" => small.first().copied(),
        };
        tx.create("product.exclusion", vals)
    });
    assert!(refusal(none).contains("하나도 없습니다"));
    db.audit()
}

#[test]
fn too_many_combinations_are_refused() -> Res<()> {
    let mut db = empty()?;
    let many = db.run(&Ctx::system(), |tx| {
        let names: Vec<String> = (0..11).map(|number| format!("{number}")).collect();
        let names: Vec<&str> = names.iter().map(|name| name.as_str()).collect();
        let box_of_all = template(tx, "상자")?;
        for side in ["가로", "세로", "높이"] {
            let values = attribute(tx, side, &names)?;
            offer(tx, box_of_all, &values)?;
        }
        Ok(())
    });
    assert!(refusal(many).contains("1,000개"));
    Ok(())
}

#[test]
fn a_new_product_becomes_the_first_of_its_options() -> Res<()> {
    let mut db = empty()?;
    let cup = db.run(&Ctx::system(), |tx| product(tx, "머그컵", "7000"))?;
    let shared = db.run(&Ctx::system(), |tx| {
        let shared = tx.link("product.product", cup, "template_id")?.unwrap_or(0);
        let colors = attribute(tx, "색", &["흰색", "검정"])?;
        offer(tx, shared, &colors)?;
        Ok(shared)
    })?;
    db.run(&Ctx::system(), |tx| {
        assert_eq!(tx.text("product.product", cup, "option_text")?, "흰색");
        assert_eq!(on_offer(tx, shared)?.len(), 2);
        // One material for all says nothing about a cup, so they stay who they are.
        let material = attribute(tx, "재질", &["도자기"])?;
        offer(tx, shared, &material)?;
        Ok(())
    })?;
    db.run(&Ctx::system(), |tx| {
        assert_eq!(tx.text("product.product", cup, "option_text")?, "흰색");
        assert_eq!(tx.links("product.product", cup, "option_ids")?.len(), 2);
        assert_eq!(tx.count("product.product", Domain::All)?, 2);
        let made_of = field("name").eq("재질: 도자기");
        let made_of = tx.search("product.option", made_of)?;
        tx.delete("product.option", &made_of)
    })?;
    db.run(&Ctx::system(), |tx| {
        assert_eq!(tx.links("product.product", cup, "option_ids")?.len(), 1);
        assert_eq!(tx.count("product.product", Domain::All)?, 2);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_product_that_was_used_is_archived_and_comes_back() -> Res<()> {
    let mut db = empty()?;
    let (shirt, colors, sizes) = shirt(&mut db)?;
    let red = colors.first().copied().unwrap_or(0);
    let small = sizes.first().copied();
    let used = db.run(&Ctx::system(), |tx| {
        let red_ones = field("option_ids").eq(red);
        let used = tx.find(
            "product.product",
            red_ones.and(field("option_ids").eq(small)),
        )?;
        tx.create("test.line", vals! { "product_id" => used })?;
        Ok(used.unwrap_or(0))
    })?;
    // Its option can't go, since the old order would not say any more what was bought.
    let gone = db.run(&Ctx::system(), |tx| tx.delete("product.option", &[red]));
    assert!(refusal(gone).contains("쓰인 옵션"));
    db.run(&Ctx::system(), |tx| {
        tx.set("product.option", red, "active", false)
    })?;
    db.run(&Ctx::system(), |tx| {
        assert_eq!(on_offer(tx, shirt)?.len(), 3);
        assert!(!tx.flag("product.product", used, "active")?);
        assert_eq!(tx.text("product.product", used, "option_text")?, "빨강, S");
        let every = field("template_id").eq(shirt);
        let every = tx.page("product.product", &Query::new(every).archived())?;
        assert_eq!(every.len(), 4, "the unused red ones are deleted");
        tx.set("product.option", red, "active", true)
    })?;
    db.run(&Ctx::system(), |tx| {
        assert_eq!(on_offer(tx, shirt)?.len(), 6);
        assert!(tx.flag("product.product", used, "active")?);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_used_product_does_not_turn_into_an_option() -> Res<()> {
    let mut db = empty()?;
    let cup = db.run(&Ctx::system(), |tx| {
        let cup = product(tx, "머그컵", "7000")?;
        tx.create("test.line", vals! { "product_id" => cup })?;
        Ok(cup)
    })?;
    db.run(&Ctx::system(), |tx| {
        let shared = tx.link("product.product", cup, "template_id")?.unwrap_or(0);
        let colors = attribute(tx, "색", &["흰색", "검정"])?;
        offer(tx, shared, &colors)?;
        Ok(())
    })?;
    db.run(&Ctx::system(), |tx| {
        assert!(!tx.flag("product.product", cup, "active")?);
        assert!(tx.links("product.product", cup, "option_ids")?.is_empty());
        assert_eq!(tx.count("product.product", Domain::All)?, 2);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn an_option_costs_extra() -> Res<()> {
    let mut db = empty()?;
    let (shirt, _, sizes) = shirt(&mut db)?;
    db.run(&Ctx::system(), |tx| {
        let large = sizes.last().copied().unwrap_or(0);
        tx.set("product.option", large, "extra", 1500)?;
        let own = field("template_id")
            .eq(shirt)
            .and(field("option_ids").eq(large));
        for id in tx.search("product.product", own)? {
            assert_eq!(tx.dec("product.product", id, "price")?, dec("11500")?);
        }
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_template_is_in_use_as_long_as_one_of_its_products_is() -> Res<()> {
    let mut db = empty()?;
    let (shirt, _, _) = shirt(&mut db)?;
    let in_use = |tx: &mut Tx| tx.flag("product.template", shirt, "active");
    let products = db.run(&Ctx::system(), |tx| {
        tx.search("product.product", field("template_id").eq(shirt))
    })?;
    let (last, others) = products.split_last().unwrap_or((&0, &[]));
    db.run(&Ctx::system(), |tx| {
        tx.write("product.product", others, vals! { "active" => false })
    })?;
    assert!(db.run(&Ctx::system(), in_use)?);
    db.run(&Ctx::system(), |tx| {
        tx.set("product.product", *last, "active", false)
    })?;
    assert!(!db.run(&Ctx::system(), in_use)?);
    db.run(&Ctx::system(), |tx| {
        tx.set("product.product", *last, "active", true)
    })?;
    assert!(db.run(&Ctx::system(), in_use)?);
    db.run(&Ctx::system(), |tx| {
        assert_eq!(on_offer(tx, shirt)?.len(), 1, "the others stay archived");
        tx.set("product.template", shirt, "active", false)
    })?;
    db.run(&Ctx::system(), |tx| {
        assert!(on_offer(tx, shirt)?.is_empty());
        tx.set("product.template", shirt, "active", true)
    })?;
    db.run(&Ctx::system(), |tx| {
        assert_eq!(on_offer(tx, shirt)?.len(), 6);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn options_can_not_be_given_by_hand() -> Res<()> {
    let mut db = empty()?;
    let (shirt, colors, sizes) = shirt(&mut db)?;
    let (red, blue) = (
        colors.first().copied().unwrap_or(0),
        colors.last().copied().unwrap_or(0),
    );
    let small = sizes.first().copied().unwrap_or(0);
    for wrong in [
        vec![red],
        vec![red, blue],
        vec![red, blue, small],
        Vec::new(),
    ] {
        let made = db.run(&Ctx::system(), |tx| {
            let vals = vals! { "template_id" => shirt, "option_ids" => wrong.clone() };
            tx.create("product.product", vals)
        });
        assert!(refusal(made).contains("맞지 않는"), "{wrong:?}");
    }
    let twice = db.run(&Ctx::system(), |tx| {
        let vals = vals! { "template_id" => shirt, "option_ids" => vec![red, small] };
        tx.create("product.product", vals)
    });
    assert!(refusal(twice).contains("이미 있습니다"));
    db.audit()
}

#[test]
fn a_whole_template_can_go() -> Res<()> {
    let mut db = empty()?;
    let (shirt, _, _) = shirt(&mut db)?;
    db.run(&Ctx::system(), |tx| tx.delete("product.template", &[shirt]))?;
    db.run(&Ctx::system(), |tx| {
        for model in ["product.product", "product.template", "product.option"] {
            let all = Query::new(Domain::All).archived();
            assert!(tx.page(model, &all)?.is_empty(), "{model}");
        }
        Ok(())
    })?;
    db.audit()
}

#[test]
fn an_option_chosen_with_the_order_makes_no_product() -> Res<()> {
    let mut db = empty()?;
    let (shirt, _, _) = shirt(&mut db)?;
    let (shirt_one, print) = db.run(&Ctx::system(), |tx| {
        let vals = vals! { "name" => "인쇄", "makes_variants" => false };
        let print = tx.create("product.attribute", vals)?;
        let vals = vals! { "attribute_id" => print, "name" => "로고", "extra" => 3000 };
        let logo = tx.create("product.attribute.value", vals)?;
        let print = offer(tx, shirt, &[logo])?;
        let one = tx.find("product.product", field("template_id").eq(shirt))?;
        Ok((one.unwrap_or(0), print))
    })?;
    db.run(&Ctx::system(), |tx| {
        assert_eq!(on_offer(tx, shirt)?.len(), 6);
        assert_eq!(app_base::product::choices(tx, shirt_one)?, print);
        let extra = app_base::product::extra_of(tx, shirt_one, &print)?;
        assert_eq!(extra, dec("3000")?);
        let red = tx.links("product.product", shirt_one, "option_ids")?;
        let wrong = app_base::product::extra_of(tx, shirt_one, &red);
        assert!(refusal(wrong).contains("고를 수 없는"));
        Ok(())
    })?;
    db.audit()
}
