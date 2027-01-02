//! What a manager closed stays closed, and who sells for one company sees nothing of another.

use crate::setup::*;
use app_base::partner;
use app_commerce::site;
use mbase::{Clock, Res};
use mkernel::*;

#[test]
fn a_catalog_for_one_stays_closed_when_that_one_is_deleted() -> Res<()> {
    let mut shop = Shop::new()?;
    let (eul, place) = (shop.eul.clone(), shop.site);
    let (other, catalog) = shop.work(|tx| {
        let vals = vals! { "name" => "병회사", "type" => "company" };
        let other = tx.create(partner::MODEL, vals)?;
        let vals = vals! { "name" => "병만", "site_id" => place, "partner_ids" => vec![other] };
        let catalog = tx.create(site::CATALOG, vals)?;
        goods(tx, "병의 것", 50, Some(catalog))?;
        Ok((other, catalog))
    })?;
    let seen = |shop: &mut Shop| -> Res<usize> {
        let body = r#"{"text":"병의 것"}"#;
        Ok(shop.ask(&eul, "products", body)?.arr("rows")?.len())
    };
    assert_eq!(seen(&mut shop)?, 0);
    // Nobody can put it off while somebody is in the list.
    shop.work(|tx| tx.set(site::CATALOG, catalog, "is_closed", false))?;
    assert!(shop.work(|tx| tx.flag(site::CATALOG, catalog, "is_closed"))?);
    shop.work(|tx| tx.delete(partner::MODEL, &[other]))?;
    let left = shop.work(|tx| tx.links(site::CATALOG, catalog, "partner_ids"))?;
    assert!(left.is_empty());
    assert_eq!(seen(&mut shop)?, 0);
    // Only somebody who means it opens it.
    shop.work(|tx| tx.set(site::CATALOG, catalog, "is_closed", false))?;
    assert_eq!(seen(&mut shop)?, 1);
    shop.end()
}

#[test]
fn a_catalog_from_before_the_flag_gets_it_at_the_first_start() -> Res<()> {
    let folder = std::env::temp_dir().join(format!("madang-drift-{}", std::process::id()));
    let mut db = Db::open(&folder, registry()?, Clock::system())?;
    let (given, open) = db.run(&Ctx::system(), |tx| {
        let vals = vals! { "name" => "병회사", "type" => "company" };
        let other = tx.create(partner::MODEL, vals)?;
        let place = tx.create(site::MODEL, vals! { "name" => "매장" })?;
        let vals = vals! { "name" => "모두", "site_id" => place };
        let open = tx.create(site::CATALOG, vals)?;
        let mut given = Vec::new();
        for active in [true, false] {
            let id = tx.create(
                site::CATALOG,
                vals! {
                    "name" => "병만", "site_id" => place, "partner_ids" => vec![other],
                    "active" => active,
                },
            )?;
            tx.set(site::CATALOG, id, "is_closed", false)?;
            given.push(id);
        }
        let done = tx.search("ir.xid", field("name").eq("commerce.closed"))?;
        assert_eq!(done.len(), 1);
        tx.delete("ir.xid", &done)?;
        Ok((given, open))
    })?;
    drop(db);
    let mut db = Db::open(&folder, registry()?, Clock::system())?;
    db.run(&Ctx::system(), |tx| {
        for id in given {
            assert!(tx.flag(site::CATALOG, id, "is_closed")?);
        }
        assert!(!tx.flag(site::CATALOG, open, "is_closed")?);
        Ok(())
    })?;
    db.audit()?;
    drop(db);
    let _ = std::fs::remove_dir_all(&folder);
    Ok(())
}

#[test]
fn the_carts_of_another_company_are_closed_with_their_lines() -> Res<()> {
    let mut shop = Shop::new()?;
    let (gap, mark) = (shop.gap.clone(), shop.mark.clone());
    shop.cart(&gap, &mark, 3)?;
    let (here, there) = shop.work(|tx| {
        let all = group(tx, app_crm::ALL)?;
        let own = tx.xid("base.company")?;
        let other = tx.create("res.company", vals! { "name" => "다른 회사" })?;
        let mut seller = |login: &str, company: i64| {
            let vals = vals! {
                "name" => login, "login" => login, "group_ids" => vec![all],
                "company_id" => company, "company_ids" => vec![company],
            };
            tx.create("res.users", vals)
        };
        Ok((seller("here", own)?, seller("there", other)?))
    })?;
    for (who, found) in [(here, 1), (there, 0)] {
        for model in ["commerce.cart", "commerce.cart.line"] {
            let count = shop
                .db
                .run(&Ctx::user(who), |tx| tx.count(model, Domain::All))?;
            assert_eq!(count, found, "{model}");
        }
    }
    shop.end()
}
