//! Two sites and what we write down ourselves: other prices and other goods, one stock, and no order that strays.

use crate::setup::*;
use app_account::entry;
use app_base::{partner, pricelist};
use app_commerce::{channel, member, order as ours, site};
use app_sale::{billing, order};
use app_stock::{complete, transfer, warehouse};
use mbase::Res;
use mkernel::*;

/// The first channel is for contracts, the second for dealers, who pay 950 for a bolt.
struct Two {
    shop: Shop,
    dealers: i64,
    staff: i64,
    /// Nobody has given this one a list of prices.
    byeong: Side,
}

fn two() -> Res<Two> {
    let mut shop = Shop::new()?;
    let (bolt, catalog, here) = (shop.bolt, shop.catalog, shop.channel);
    let (gap, eul) = (shop.gap.member, shop.eul.member);
    let (dealers, staff, byeong) = shop.work(|tx| {
        let rule = Cmd::Create(vals! {
            "scope" => "product", "product_id" => bolt, "method" => "fixed", "price" => 950,
        });
        // For no country and after the others, so nobody gets it by chance.
        let vals = vals! {
            "name" => format!("{SECRET} 대리점 가격표"), "rule_ids" => vec![rule], "sequence" => 999,
        };
        let list = tx.create(pricelist::MODEL, vals)?;
        let vals = vals! {
            "name" => "대리점", "pricelist_id" => list, "catalog_ids" => vec![catalog],
        };
        let dealers = tx.create(channel::MODEL, vals)?;
        let vals = vals! { "name" => "전화", "kind" => channel::STAFF };
        let staff = tx.create(channel::MODEL, vals)?;
        for who in [gap, eul] {
            let both = vals! { "channel_ids" => vec![here, dealers] };
            tx.write(member::MODEL, &[who], both)?;
        }
        let vals = vals! { "name" => "병회사", "type" => "company" };
        let customer = tx.create(partner::MODEL, vals)?;
        let vals = vals! { "name" => "병 구매자", "type" => "contact", "parent_id" => customer };
        let person = tx.create(partner::MODEL, vals)?;
        let id = join(tx, here, person, "byeong@example.com")?;
        tx.set(member::MODEL, id, "channel_ids", vec![here, dealers])?;
        let (ctx, _) = member::entrance(tx, id, dealers)?.unwrap();
        let byeong = Side {
            member: id,
            ctx,
            customer,
            person,
        };
        Ok((dealers, staff, byeong))
    })?;
    Ok(Two {
        shop,
        dealers,
        staff,
        byeong,
    })
}

impl Two {
    /// The same shop, as the site of this channel sees it.
    fn at(&mut self, channel: i64) -> &mut Shop {
        self.shop.channel = channel;
        &mut self.shop
    }

    fn price(&mut self, channel: i64, side: &Side) -> Res<String> {
        let mark = self.shop.mark.clone();
        let body = format!(r#"{{"lines":[{{"mark":"{mark}","quantity":1}}]}}"#);
        let told = self.shop.ask_at(side, channel, "prices", &body)?;
        Ok(told.arr("rows")?[0].dec("price")?.to_string())
    }
}

fn rows(shop: &mut Shop, side: &Side, channel: i64, path: &str) -> Res<Vec<String>> {
    let told = shop.ask_at(side, channel, path, "{}")?;
    let rows = told.arr("rows")?;
    rows.iter()
        .map(|it| Ok(it.str("name")?.to_string()))
        .collect()
}

#[test]
fn the_list_of_the_customer_comes_before_that_of_the_channel() -> Res<()> {
    let mut two = two()?;
    let (here, dealers) = (two.shop.channel, two.dealers);
    let (gap, byeong, mark) = (
        two.shop.gap.clone(),
        two.byeong.clone(),
        two.shop.mark.clone(),
    );
    // The lists of the others are open to all in this company, so the first of them would be for everybody.
    two.shop.work(|tx| {
        let other = tx.search(pricelist::MODEL, field("name").contains("회사 가격표"))?;
        for list in other {
            let customers = tx.search(partner::MODEL, field("pricelist_id").eq(list))?;
            assert!(!customers.is_empty());
        }
        let vals = vals! { "name" => "정가", "sequence" => 0 };
        tx.create(pricelist::MODEL, vals)?;
        Ok(())
    })?;
    for (channel, side, one) in [
        (here, &gap, "850"),
        (dealers, &gap, "850"),
        (here, &byeong, "1000"),
        (dealers, &byeong, "950"),
    ] {
        assert_eq!(
            dec(&two.price(channel, side)?),
            dec(one),
            "{channel} {}",
            side.customer
        );
        let (_, total) = two.at(channel).cart(side, &mark, 1)?;
        assert_eq!(dec(&total), dec(one).mul(dec("1.1"))?);
    }
    two.shop.end()
}

#[test]
fn what_one_does_in_one_channel_is_not_in_the_other() -> Res<()> {
    let mut two = two()?;
    let (here, dealers) = (two.shop.channel, two.dealers);
    let (gap, mark, bolt) = (two.shop.gap.clone(), two.shop.mark.clone(), two.shop.bolt);
    two.shop.work(|tx| give(tx, bolt, "500"))?;
    let (cart, total) = two.at(here).cart(&gap, &mark, 120)?;
    let nowhere = "0".repeat(32);
    for (path, body) in [
        ("cart/one", r#"{"cart":"MARK"}"#.to_string()),
        ("cart/total", r#"{"cart":"MARK"}"#.to_string()),
        ("orders/new", placing("MARK", 1, &total)),
    ] {
        let mut say = |mark: &str| {
            let body = body.replace("MARK", mark);
            said(&two.shop.ask_at(&gap, dealers, path, &body))
        };
        let other = say(&cart);
        assert!(other.starts_with("404"), "{path}: {other}");
        assert_eq!(other, say(&nowhere), "{path}");
    }
    let mut orders = Vec::new();
    for channel in [here, dealers] {
        orders.push(two.at(channel).order(&gap, &mark, 10)?);
    }
    two.shop.work(|tx| {
        for id in tx.search(order::MODEL, Domain::All)? {
            order::confirm(tx, id)?;
            let out = tx.find(transfer::MODEL, field("sale_id").eq(id))?.unwrap();
            let today = tx.today();
            complete::complete(tx, out, today)?;
            let due = billing::due(tx, id)?;
            let bill = billing::create(tx, &[due])?;
            entry::post(tx, &bill)?;
        }
        Ok(())
    })?;
    for path in ["orders", "shipments", "invoices"] {
        let first = rows(&mut two.shop, &gap, here, path)?;
        let second = rows(&mut two.shop, &gap, dealers, path)?;
        assert_eq!((first.len(), second.len()), (1, 1), "{path}");
        assert_ne!(first, second, "{path}");
    }
    let mark = orders[0].path("/order/mark").unwrap().as_str().unwrap();
    let body = format!(r#"{{"mark":"{mark}"}}"#);
    assert!(two.shop.ask_at(&gap, here, "orders/one", &body).is_ok());
    let told = said(&two.shop.ask_at(&gap, dealers, "orders/one", &body));
    assert!(told.starts_with("404"), "{told}");
    two.shop.end()
}

#[test]
fn whoever_is_in_one_channel_is_not_in_the_other() -> Res<()> {
    let mut two = two()?;
    let (here, dealers, staff) = (two.shop.channel, two.dealers, two.staff);
    let (gap, email) = (two.shop.gap.clone(), "gap@example.com");
    two.shop.work(|tx| {
        tx.set(member::MODEL, gap.member, "channel_ids", vec![dealers])?;
        assert!(member::by_email(tx, dealers, email)?.is_some());
        assert!(member::entrance(tx, gap.member, dealers)?.is_some());
        for closed in [here, staff, 0] {
            assert!(member::by_email(tx, closed, email)?.is_none());
            assert!(member::entrance(tx, gap.member, closed)?.is_none());
        }
        let code = member::invite(tx, gap.member)?;
        assert_eq!(member::invited(tx, here, &code)?, None);
        assert_eq!(member::invited(tx, dealers, &code)?, Some(gap.member));
        Ok(())
    })?;
    assert!(two.shop.ask_at(&gap, dealers, "me", "{}").is_ok());
    assert!(two.shop.ask_at(&gap, here, "me", "{}").is_err());
    two.shop.end()
}

#[test]
fn an_order_keeps_the_channel_in_which_it_came() -> Res<()> {
    let mut two = two()?;
    let (here, dealers, staff) = (two.shop.channel, two.dealers, two.staff);
    let (gap, mark, seller) = (two.shop.gap.clone(), two.shop.mark.clone(), two.shop.seller);
    two.at(here).order(&gap, &mark, 1)?;
    let id = two.shop.work(|tx| {
        let id = tx.find(order::MODEL, Domain::All)?.unwrap();
        tx.set(member::MODEL, gap.member, "channel_ids", vec![dealers])?;
        assert_eq!(tx.link(order::MODEL, id, ours::CHANNEL)?, Some(here));
        Ok(id)
    })?;
    // Nobody writes another one, neither where people work nor in code.
    for other in [Value::Ref(dealers), Value::Null] {
        let vals = vals! { ours::CHANNEL => other.clone() };
        let written = two
            .shop
            .work(|tx| tx.write(order::MODEL, &[id], vals.clone()));
        assert!(written.is_err(), "{other:?}");
        let saved = two.shop.db.run(&Ctx::user(seller), |tx| {
            let seen = tx.int(order::MODEL, id, "write_seq")?;
            tx.save(order::MODEL, Some(id), seen, vals)
        });
        assert!(saved.is_err(), "{other:?}");
    }
    // A copy is written down by one of us, and so is what nobody has sent.
    let person = gap.person;
    let (copy, own) = two.shop.db.run(&Ctx::user(seller), |tx| {
        let copy = tx.copy(order::MODEL, id, vals! {})?;
        let own = tx.create(order::MODEL, vals! { "partner_id" => person })?;
        Ok((copy, own))
    })?;
    two.shop.work(|tx| {
        for it in [copy, own] {
            assert_eq!(tx.link(order::MODEL, it, ours::CHANNEL)?, Some(staff));
        }
        Ok(())
    })?;
    two.shop.end()
}

#[test]
fn one_invoice_for_orders_from_two_sites_is_shown_at_both() -> Res<()> {
    let mut two = two()?;
    let (here, dealers) = (two.shop.channel, two.dealers);
    let (gap, eul, mark, bolt) = (
        two.shop.gap.clone(),
        two.shop.eul.clone(),
        two.shop.mark.clone(),
        two.shop.bolt,
    );
    two.shop.work(|tx| give(tx, bolt, "500"))?;
    for channel in [here, dealers] {
        two.at(channel).order(&gap, &mark, 10)?;
    }
    two.shop.work(|tx| {
        let mut all = Vec::new();
        for id in tx.search(order::MODEL, Domain::All)? {
            order::confirm(tx, id)?;
            let out = tx.find(transfer::MODEL, field("sale_id").eq(id))?.unwrap();
            let today = tx.today();
            complete::complete(tx, out, today)?;
            all.push(billing::due(tx, id)?);
        }
        let bill = billing::create(tx, &all)?;
        assert_eq!(bill.len(), 1);
        entry::post(tx, &bill)
    })?;
    for channel in [here, dealers] {
        assert_eq!(rows(&mut two.shop, &gap, channel, "invoices")?.len(), 1);
        assert_eq!(rows(&mut two.shop, &gap, channel, "orders")?.len(), 1);
        assert!(rows(&mut two.shop, &eul, channel, "invoices")?.is_empty());
    }
    two.shop.end()
}

/// What somebody has said on the telephone is theirs too, whichever site they come to.
#[test]
fn what_we_wrote_down_is_shown_at_every_site() -> Res<()> {
    let mut two = two()?;
    let (here, dealers) = (two.shop.channel, two.dealers);
    let (gap, eul, bolt) = (two.shop.gap.clone(), two.shop.eul.clone(), two.shop.bolt);
    let (person, seller) = (gap.person, two.shop.seller);
    two.shop.work(|tx| {
        let lines = vec![Cmd::Create(vals! { "product_id" => bolt, "quantity" => 2 })];
        let vals = vals! { "partner_id" => person, "user_id" => seller, "line_ids" => lines };
        let id = tx.create(order::MODEL, vals)?;
        order::confirm(tx, id)
    })?;
    for channel in [here, dealers] {
        assert_eq!(rows(&mut two.shop, &gap, channel, "orders")?.len(), 1);
        assert!(rows(&mut two.shop, &eul, channel, "orders")?.is_empty());
    }
    two.shop.end()
}

#[test]
fn two_channels_have_one_stock() -> Res<()> {
    let mut two = two()?;
    let (here, dealers) = (two.shop.channel, two.dealers);
    let (gap, eul, mark, bolt) = (
        two.shop.gap.clone(),
        two.shop.eul.clone(),
        two.shop.mark.clone(),
        two.shop.bolt,
    );
    two.shop.work(|tx| {
        give(tx, bolt, "1")?;
        for channel in [here, dealers] {
            tx.set(channel::MODEL, channel, "confirms_itself", true)?;
        }
        Ok(())
    })?;
    let body = format!(r#"{{"lines":[{{"mark":"{mark}","quantity":1}}]}}"#);
    let word = |two: &mut Two, side: &Side, channel: i64| -> Res<String> {
        let told = two.shop.ask_at(side, channel, "prices", &body)?;
        Ok(told.arr("rows")?[0].str("stock")?.to_string())
    };
    assert_eq!(word(&mut two, &gap, here)?, "있음");
    assert_eq!(word(&mut two, &eul, dealers)?, "있음");
    two.at(here).order(&gap, &mark, 1)?;
    assert_ne!(word(&mut two, &eul, dealers)?, "있음");
    two.at(dealers).order(&eul, &mark, 1)?;
    two.shop.work(|tx| {
        let stock = app_stock::levels::of(tx, bolt, None)?;
        assert_eq!((stock.reserved, stock.free), (dec("1"), dec("0")));
        assert_eq!(stock.going, dec("2"));
        Ok(())
    })?;
    // Another warehouse has some: its channel says so, and it goes out there.
    let (far, company) = two.shop.work(|tx| {
        let company = tx.xid("base.company")?;
        let vals = vals! { "name" => "먼 창고", "code" => "FAR", "company_id" => company };
        let far = tx.create(warehouse::MODEL, vals)?;
        give_at(tx, far, bolt, "5")?;
        Ok((far, company))
    })?;
    assert_ne!(word(&mut two, &gap, here)?, "있음");
    two.shop
        .work(|tx| tx.set(channel::MODEL, dealers, "warehouse_id", far))?;
    assert_ne!(word(&mut two, &gap, here)?, "있음");
    assert_eq!(word(&mut two, &gap, dealers)?, "있음");
    two.at(dealers).order(&gap, &mark, 1)?;
    two.shop.work(|tx| {
        let last = Query::new(Domain::All).order("id desc").page(0, 1);
        let last = tx.page(order::MODEL, &last)?[0];
        assert_eq!(tx.link(order::MODEL, last, "warehouse_id")?, Some(far));
        let near = warehouse::of_company(tx, company)?;
        assert_ne!(near, far);
        Ok(())
    })?;
    two.shop.end()
}

#[test]
fn what_cannot_be_put_together_is_refused() -> Res<()> {
    let mut two = two()?;
    let (here, dealers, staff) = (two.shop.channel, two.dealers, two.staff);
    let gap = two.shop.gap.clone();
    let mut refused = |what: &str, work: &dyn Fn(&mut Tx) -> Res<()>| {
        assert!(two.shop.work(work).is_err(), "{what}");
    };
    refused("a second one for staff", &|tx| {
        let vals = vals! { "name" => "방문", "kind" => channel::STAFF };
        tx.create(channel::MODEL, vals).map(|_| ())
    });
    refused("a site for staff", &|tx| {
        let vals = vals! { "name" => "안", "channel_id" => staff };
        tx.create(site::MODEL, vals).map(|_| ())
    });
    refused("a site of nothing", &|tx| {
        tx.create(site::MODEL, vals! { "name" => "안" }).map(|_| ())
    });
    refused("two sites", &|tx| {
        for name in ["하나", "둘"] {
            let vals = vals! { "name" => name, "channel_id" => here };
            tx.create(site::MODEL, vals)?;
        }
        Ok(())
    });
    for channels in [vec![], vec![staff], vec![dealers, staff]] {
        refused("a customer among the staff or nowhere", &|tx| {
            tx.set(member::MODEL, gap.member, "channel_ids", channels.clone())
        });
    }
    refused("another way in", &|tx| {
        tx.set(channel::MODEL, here, "kind", channel::STAFF)
    });
    refused("another company", &|tx| {
        let other = tx.create("res.company", vals! { "name" => "다른 회사" })?;
        tx.set(channel::MODEL, here, "company_id", other)
    });
    refused("no more, with accounts", &|tx| {
        tx.delete(channel::MODEL, &[dealers])
    });
    refused("goods of another company", &|tx| {
        let other = tx.create("res.company", vals! { "name" => "다른 회사" })?;
        let vals = vals! { "name" => "남의 것", "company_id" => other };
        let catalog = tx.create(channel::CATALOG, vals)?;
        put(tx, here, catalog)
    });
    two.shop.end()
}

#[test]
fn a_site_opens_its_own_channel_while_both_are_in_use() -> Res<()> {
    let mut two = two()?;
    let (here, dealers) = (two.shop.channel, two.dealers);
    two.shop.work(|tx| {
        let mut codes = Vec::new();
        for channel in [here, dealers] {
            let vals = vals! { "name" => "사이트", "channel_id" => channel };
            let id = tx.create(site::MODEL, vals)?;
            codes.push((id, tx.text(site::MODEL, id, "code")?));
        }
        assert_ne!(codes[0].1, codes[1].1);
        assert_eq!(codes[0].1.len(), 16);
        assert_eq!(site::opens(tx, &codes[0].1)?, Some(here));
        assert_eq!(site::opens(tx, &codes[1].1)?, Some(dealers));
        for wrong in ["", "x", "0000000000000000"] {
            assert_eq!(site::opens(tx, wrong)?, None);
        }
        tx.set(site::MODEL, codes[0].0, "active", false)?;
        tx.set(channel::MODEL, dealers, "active", false)?;
        for (_, code) in &codes {
            assert_eq!(site::opens(tx, code)?, None);
        }
        Ok(())
    })?;
    two.shop.end()
}
