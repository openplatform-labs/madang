use crate::setup::{currency, empty, rate, refusal, user};
use mbase::Res;
use mkernel::*;

#[test]
fn a_company_and_its_partner_have_one_name() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let shop = tx.create("res.company", vals! { "name" => "가상상사" })?;
        let partner = tx.link("res.company", shop, "partner_id")?.unwrap_or(0);
        assert_eq!(tx.text("res.partner", partner, "name")?, "가상상사");
        tx.set("res.company", shop, "name", "가상무역")?;
        assert_eq!(tx.text("res.partner", partner, "name")?, "가상무역");
        tx.set("res.partner", partner, "name", "가상유통")?;
        assert_eq!(tx.text("res.company", shop, "name")?, "가상유통");
        // What it shows of its partner is written there.
        tx.set("res.company", shop, "business_number", "0001234560")?;
        let number = tx.text("res.partner", partner, "business_number")?;
        assert_eq!(number, "000-12-34560");
        Ok(())
    })?;
    db.audit()
}

#[test]
fn the_currency_of_a_company_stays_in_use() -> Res<()> {
    let mut db = empty()?;
    let (won, dollar) = db.run(&Ctx::system(), |tx| {
        let (won, dollar) = (currency(tx, "KRW")?, currency(tx, "USD")?);
        assert!(!tx.flag("res.currency", dollar, "active")?);
        let vals = vals! { "name" => "Sample Inc", "currency_id" => dollar };
        tx.create("res.company", vals)?;
        Ok((won, dollar))
    })?;
    db.run(&Ctx::system(), |tx| {
        assert!(tx.flag("res.currency", dollar, "active")?);
        Ok(())
    })?;
    for currency in [won, dollar] {
        let archived = db.run(&Ctx::system(), |tx| {
            tx.set("res.currency", currency, "active", false)
        });
        assert!(refusal(archived).contains("보관할 수 없습니다"));
    }
    db.audit()
}

#[test]
fn a_company_with_rates_keeps_its_currency() -> Res<()> {
    let mut db = empty()?;
    let company = db.run(&Ctx::system(), |tx| {
        rate(tx, "USD", "2026-12-01", "1380")?;
        tx.xid("base.company")
    })?;
    let changed = db.run(&Ctx::system(), |tx| {
        let euro = currency(tx, "EUR")?;
        tx.set("res.company", company, "currency_id", euro)
    });
    assert!(refusal(changed).contains("환율"));
    Ok(())
}

#[test]
fn the_company_of_an_active_user_and_its_partner_stay_in_use() -> Res<()> {
    let mut db = empty()?;
    let (shop, clerk) = db.run(&Ctx::system(), |tx| {
        let shop = tx.create("res.company", vals! { "name" => "가상상사" })?;
        let clerk = user(tx, "clerk", &["base.user"])?;
        let there = vals! { "company_ids" => vec![shop], "company_id" => shop };
        tx.write("res.users", &[clerk], there)?;
        Ok((shop, clerk))
    })?;
    let archive = |tx: &mut Tx| tx.set("res.company", shop, "active", false);
    assert!(refusal(db.run(&Ctx::system(), archive)).contains("clerk"));
    let partner = db.run(&Ctx::system(), |tx| {
        let partner = tx.link("res.company", shop, "partner_id")?.unwrap_or(0);
        tx.set("res.partner", partner, "active", false)
    });
    assert!(refusal(partner).contains("우리 회사"));
    db.run(&Ctx::system(), |tx| {
        tx.set("res.users", clerk, "active", false)
    })?;
    db.run(&Ctx::system(), archive)?;
    db.audit()
}
