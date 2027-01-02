//! Over the limit nothing is refused and nothing confirms itself. And ordering once more what was ordered.

use crate::approvals::team;
use crate::setup::*;
use app_account::entry;
use app_base::{partner, product};
use app_commerce::{channel, member};
use app_sale::{billing, credit, line, order};
use app_stock::{complete, transfer};
use mbase::{Dec, Json, Res};
use mkernel::*;

fn limit(shop: &mut Shop, customer: i64, amount: &str) -> Res<()> {
    let (channel, amount) = (shop.channel, dec(amount));
    shop.work(|tx| {
        tx.set(channel::MODEL, channel, "confirms_itself", true)?;
        let vals = vals! { credit::LIMITED => true, credit::LIMIT => amount };
        tx.write(partner::MODEL, &[customer], vals)
    })
}

fn used(shop: &mut Shop, customer: i64) -> Res<Dec> {
    shop.work(|tx| {
        let company = tx.company().unwrap();
        credit::used(tx, customer, company)
    })
}

fn states(shop: &mut Shop) -> Res<Vec<String>> {
    shop.work(|tx| {
        let mut all = Vec::new();
        for id in tx.page(order::MODEL, &Query::new(Domain::All).order("id"))? {
            all.push(tx.text(order::MODEL, id, "state")?);
        }
        Ok(all)
    })
}

#[test]
fn what_goes_over_the_limit_waits_for_us() -> Res<()> {
    for mut shop in Shop::each()? {
        let (gap, mark) = (shop.gap.clone(), shop.mark.clone());
        // Two of 105,600 fit exactly, and not a won more.
        limit(&mut shop, gap.customer, "211200")?;
        for _ in 0..2 {
            let told = shop.order(&gap, &mark, 120)?;
            assert_eq!(told.path("/order/state").unwrap().as_str(), Some("확정"));
        }
        assert_eq!(used(&mut shop, gap.customer)?, dec("211200"));
        let told = shop.order(&gap, &mark, 1)?;
        // They hear nothing of a limit.
        assert_eq!(told.path("/order/state").unwrap().as_str(), Some("접수"));
        assert!(!told.to_string().contains("여신"), "{told}");
        assert_eq!(states(&mut shop)?, ["confirmed", "confirmed", "sent"]);
        // The other customer has no limit, and theirs is none of this one's.
        let eul = shop.eul.clone();
        let told = shop.order(&eul, &mark, 5000)?;
        assert_eq!(told.path("/order/state").unwrap().as_str(), Some("확정"));
        shop.end()?;
    }
    Ok(())
}

#[test]
fn an_invoice_is_counted_once_until_it_is_paid() -> Res<()> {
    let mut shop = Shop::new()?;
    let (gap, mark) = (shop.gap.clone(), shop.mark.clone());
    limit(&mut shop, gap.customer, "1000000")?;
    shop.order(&gap, &mark, 120)?;
    let whole = dec("105600");
    assert_eq!(used(&mut shop, gap.customer)?, whole);
    let bolt = shop.bolt;
    let invoice = shop.work(|tx| {
        give(tx, bolt, "500")?;
        let id = tx.find(order::MODEL, Domain::All)?.unwrap();
        let out = tx.find(transfer::MODEL, field("sale_id").eq(id))?.unwrap();
        let today = tx.today();
        complete::complete(tx, out, today)?;
        let bill = billing::due(tx, id)?;
        Ok(billing::create(tx, &[bill])?[0])
    })?;
    // Drafted, posted, paid in part, paid.
    assert_eq!(used(&mut shop, gap.customer)?, whole);
    shop.work(|tx| entry::post(tx, &[invoice]))?;
    assert_eq!(used(&mut shop, gap.customer)?, whole);
    for (amount, left) in [("5600", "100000"), ("100000", "0")] {
        shop.work(|tx| {
            let vals = vals! { "amount" => dec(amount) };
            tx.run_action(entry::MODEL, "pay", &[invoice], &vals)?;
            Ok(())
        })?;
        assert_eq!(used(&mut shop, gap.customer)?, dec(left));
    }
    shop.end()
}

#[test]
fn a_yes_at_the_customer_does_not_lift_the_limit() -> Res<()> {
    let mut team = team()?;
    let (approver, customer) = (team.approver.clone(), team.buyer.customer);
    limit(&mut team.shop, customer, "105599")?;
    let (cart, total) = team.asked(120)?;
    team.shop
        .ask(&approver, "approvals/accept", &placing(&cart, 1, &total))?;
    assert_eq!(states(&mut team.shop)?, ["sent"]);
    let seller = team.shop.seller;
    team.shop.db.run(&Ctx::user(seller), |tx| {
        let id = tx.find(order::MODEL, Domain::All)?.unwrap();
        assert!(tx.flag(order::MODEL, id, credit::OVER)?);
        // Whoever confirms is asked first, and the history says that they did.
        let asked = tx.run_action(order::MODEL, "confirm", &[id], &vals! {})?;
        assert!(matches!(asked, Outcome::Dialog { name, .. } if name == "sale.confirm_over"));
        assert_eq!(tx.text(order::MODEL, id, "state")?, "sent");
        tx.run_action(order::MODEL, "confirm", &[id], &vals! { "asked" => true })?;
        assert_eq!(tx.text(order::MODEL, id, "state")?, "confirmed");
        let history = tx.history(order::MODEL, id)?;
        assert!(history.iter().any(|it| it.body.contains("여신 한도")));
        // They don't learn how much it is.
        assert!(tx.get(partner::MODEL, customer, credit::LIMIT).is_err());
        Ok(())
    })?;
    team.shop.end()
}

#[test]
fn a_limit_of_nothing_is_one() -> Res<()> {
    let mut shop = Shop::new()?;
    let (gap, mark) = (shop.gap.clone(), shop.mark.clone());
    limit(&mut shop, gap.customer, "0")?;
    shop.order(&gap, &mark, 1)?;
    assert_eq!(states(&mut shop)?, ["sent"]);
    shop.end()
}

#[test]
fn what_was_ordered_is_ordered_again_at_the_prices_of_today() -> Res<()> {
    for mut shop in Shop::each()? {
        let (gap, mark, catalog) = (shop.gap.clone(), shop.mark.clone(), shop.catalog);
        let made = shop.order(&gap, &mark, 120)?;
        let made = made.path("/order/mark").and_then(Json::as_str).unwrap();
        let nut = shop.work(|tx| {
            let nut = goods(tx, "너트", 100, Some(catalog))?;
            let id = tx.find(order::MODEL, Domain::All)?.unwrap();
            for (product, quantity) in [(nut, "3"), (nut, "4")] {
                let vals = vals! {
                    "order_id" => id, "product_id" => product, "quantity" => dec(quantity),
                };
                tx.create(line::MODEL, vals)?;
            }
            Ok(nut)
        })?;
        let body = format!(r#"{{"mark":"{made}"}}"#);
        let told = shop.ask(&gap, "orders/again", &body)?;
        let lines = told.arr("lines")?;
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].str("mark")?, mark);
        assert_eq!(lines[1].dec("quantity")?, dec("7"));
        assert!(!told.to_string().contains("price"));
        shop.work(|tx| {
            let template = tx.link(product::MODEL, nut, "template_id")?.unwrap();
            tx.set(product::TEMPLATE, template, "can_sell", false)
        })?;
        let told = shop.ask(&gap, "orders/again", &body)?;
        assert_eq!(told.arr("lines")?.len(), 1);
        assert_eq!(told.arr("gone")?.len(), 1);
        shop.work(|tx| tx.set(member::MODEL, gap.member, "role", member::VIEWER))?;
        assert!(said(&shop.ask(&gap, "orders/again", &body)).starts_with("403"));
        shop.end()?;
    }
    Ok(())
}
