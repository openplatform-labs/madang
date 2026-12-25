use crate::setup::{child, empty, partner, refusal};
use app_base::partner::address_for;
use mbase::Res;
use mkernel::*;

const FIELDS: [&str; 3] = ["zip", "city", "street"];

fn place(street: &str) -> Vals {
    vals! { "zip" => "00123", "city" => "가상구", "street" => street }
}

fn street(tx: &mut Tx, id: i64) -> Res<String> {
    tx.text("res.partner", id, "street")
}

#[test]
fn a_contact_sits_where_its_company_sits() -> Res<()> {
    let mut db = empty()?;
    let (person, store) = db.run(&Ctx::system(), |tx| {
        let shop = partner(tx, "가상상사")?;
        let person = child(tx, shop, "contact", "김모의")?;
        let store = child(tx, shop, "delivery", "")?;
        tx.write("res.partner", &[store], place("창고길 1"))?;
        tx.write("res.partner", &[shop], place("본사길 1"))?;
        assert_eq!(street(tx, person)?, "본사길 1");
        assert_eq!(street(tx, store)?, "창고길 1");
        Ok((person, store))
    })?;
    let own = db.run(&Ctx::system(), |tx| {
        tx.set("res.partner", person, "street", "집길 1")
    });
    assert!(refusal(own).contains("종류"));
    db.run(&Ctx::system(), |tx| {
        // As another kind of address it may be elsewhere, and coming back it follows again.
        let home = vals! { "type" => "other", "street" => "집길 1" };
        tx.write("res.partner", &[person], home)?;
        assert_eq!(street(tx, person)?, "집길 1");
        tx.set("res.partner", person, "type", "contact")?;
        assert_eq!(street(tx, person)?, "본사길 1");
        tx.write(
            "res.partner",
            &[store],
            vals! { "type" => "contact", "name" => "박가상" },
        )?;
        assert_eq!(street(tx, store)?, "본사길 1");
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_contact_of_a_company_without_an_address_keeps_its_own() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let shop = partner(tx, "가상상사")?;
        let person = child(tx, shop, "contact", "김모의")?;
        tx.write("res.partner", &[person], place("집길 1"))?;
        for field in FIELDS {
            assert!(tx.text("res.partner", shop, field)?.is_empty());
        }
        assert_eq!(street(tx, person)?, "집길 1");
        Ok(())
    })?;
    db.audit()
}

/// Goods for somebody must not go to a company that they have left.
#[test]
fn the_address_of_a_company_stays_with_it() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let first = partner(tx, "가상상사")?;
        tx.write("res.partner", &[first], place("본사길 1"))?;
        let second = partner(tx, "모의상사")?;
        let person = child(tx, first, "contact", "김모의")?;
        assert_eq!(street(tx, person)?, "본사길 1");
        tx.set("res.partner", person, "parent_id", second)?;
        for field in FIELDS {
            assert_eq!(tx.text("res.partner", person, field)?, "");
        }
        // What somebody has typed is theirs.
        tx.write("res.partner", &[person], place("집길 1"))?;
        let third = partner(tx, "가짜상사")?;
        tx.set("res.partner", person, "parent_id", third)?;
        assert_eq!(street(tx, person)?, "집길 1");
        tx.set("res.partner", person, "parent_id", first)?;
        assert_eq!(street(tx, person)?, "본사길 1");
        // Another kind of address is their own, even if it is the same.
        let store = child(tx, first, "delivery", "")?;
        tx.write("res.partner", &[store], place("본사길 1"))?;
        let moved = vals! { "parent_id" => second, "type" => "delivery" };
        tx.write("res.partner", &[store], moved)?;
        assert_eq!(street(tx, store)?, "본사길 1");
        Ok(())
    })?;
    db.audit()
}

#[test]
fn every_kind_of_address_has_an_answer_in_the_same_company() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let shop = partner(tx, "가상상사")?;
        for kind in ["contact", "invoice", "delivery"] {
            assert_eq!(address_for(tx, shop, kind)?, shop);
        }
        let person = child(tx, shop, "contact", "김모의")?;
        // Nobody said that he takes the invoices.
        assert_eq!(address_for(tx, shop, "invoice")?, shop);
        assert_eq!(address_for(tx, person, "invoice")?, person);
        let billing = child(tx, shop, "invoice", "")?;
        let store = child(tx, shop, "delivery", "")?;
        let gate = child(tx, store, "delivery", "뒷문")?;
        assert_eq!(address_for(tx, shop, "invoice")?, billing);
        // The nearest one wins, also from a contact, whose own address book is empty.
        assert_eq!(address_for(tx, shop, "delivery")?, store);
        assert_eq!(address_for(tx, person, "delivery")?, store);
        assert_eq!(address_for(tx, gate, "delivery")?, gate);
        assert_eq!(address_for(tx, gate, "invoice")?, billing);
        for id in [shop, person, billing, store, gate] {
            for kind in ["contact", "invoice", "delivery"] {
                let found = address_for(tx, id, kind)?;
                let top = tx.link("res.partner", found, "commercial_id")?;
                assert_eq!(top, Some(shop));
            }
        }
        Ok(())
    })?;
    db.audit()
}

#[test]
fn an_address_is_written_in_the_order_of_its_country() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let shop = partner(tx, "가상상사")?;
        let mut here = place("모의로 1");
        here.put("street2", "2층");
        here.put("country_id", tx.xid("base.country/KR")?);
        here.put("state_id", tx.xid("base.state/KR-11")?);
        tx.write("res.partner", &[shop], here)?;
        let text = tx.text("res.partner", shop, "address")?;
        assert_eq!(text, "서울특별시 가상구 모의로 1, 2층");
        let mut there = place("1 Sample Street");
        there.put("zip", "00000");
        there.put("city", "Sampletown");
        there.put("country_id", tx.xid("base.country/US")?);
        let other = partner(tx, "Sample Inc")?;
        tx.write("res.partner", &[other], there)?;
        let text = tx.text("res.partner", other, "address")?;
        assert_eq!(text, "1 Sample Street, Sampletown, 00000, 미국");
        Ok(())
    })
}

#[test]
fn a_province_belongs_to_its_country() -> Res<()> {
    let mut db = empty()?;
    let abroad = db.run(&Ctx::system(), |tx| {
        let vals = vals! {
            "name" => "Sample Inc",
            "country_id" => tx.xid("base.country/US")?,
            "state_id" => tx.xid("base.state/KR-11")?,
        };
        tx.create("res.partner", vals)
    });
    assert!(refusal(abroad).contains("시·도"));
    Ok(())
}
