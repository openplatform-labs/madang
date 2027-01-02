//! What needs a yes at the customer's own company: who may order alone, who decides about whom, and that nothing becomes an order
//! around it.

use crate::setup::*;
use app_base::{partner, product};
use app_commerce::{evidence, member, order as ours};
use app_sale::order;
use mbase::{Json, Res};
use mkernel::*;

pub struct Team {
    pub shop: Shop,
    /// Buys, and may order nothing alone.
    pub buyer: Side,
    pub approver: Side,
    pub other: Side,
    pub admin: Side,
    pub viewer: Side,
}

pub fn team() -> Res<Team> {
    team_of(Shop::new()?)
}

pub fn team_of(mut shop: Shop) -> Res<Team> {
    let gap = shop.gap.clone();
    let channel = shop.channel;
    shop.work(|tx| tx.set(member::MODEL, gap.member, member::ALONE, member::NEVER))?;
    let mut add = |name: &str, role: &str| {
        let customer = gap.customer;
        shop.work(|tx| {
            let person = tx.create(
                partner::MODEL,
                vals! { "name" => name, "type" => "contact", "parent_id" => customer },
            )?;
            let id = join(tx, channel, person, &format!("{role}{person}@example.com"))?;
            tx.set(member::MODEL, id, "role", role)?;
            let (ctx, _) = member::entrance(tx, id, channel)?.unwrap();
            Ok(Side {
                member: id,
                ctx,
                customer,
                person,
            })
        })
    };
    let approver = add("갑 승인자", member::APPROVER)?;
    let other = add("갑 둘째 승인자", member::APPROVER)?;
    let admin = add("갑 관리자", member::ADMIN)?;
    let viewer = add("갑 조회", member::VIEWER)?;
    Ok(Team {
        shop,
        buyer: gap,
        approver,
        other,
        admin,
        viewer,
    })
}

pub fn all_orders(shop: &mut Shop) -> Res<usize> {
    shop.work(|tx| tx.count(order::MODEL, Domain::All))
}

fn deciding(cart: &str, total: &str) -> String {
    placing(cart, 1, total)
}

impl Team {
    /// A cart that waits for a yes.
    pub fn asked(&mut self, quantity: i64) -> Res<(String, String)> {
        let (buyer, mark) = (self.buyer.clone(), self.shop.mark.clone());
        let (cart, total) = self.shop.cart(&buyer, &mark, quantity)?;
        let told = self
            .shop
            .ask(&buyer, "approvals/ask", &placing(&cart, 1, &total))?;
        assert_eq!(told.to_string(), r#"{"asked":true}"#);
        Ok((cart, total))
    }
}

#[test]
fn the_example_of_the_design() -> Res<()> {
    let mut team = team()?;
    let (buyer, approver) = (team.buyer.clone(), team.approver.clone());
    let (cart, total) = team.asked(120)?;
    assert_eq!(dec(&total), dec("105600"));
    assert_eq!(all_orders(&mut team.shop)?, 0);
    let me = team.shop.ask(&approver, "me", "{}")?;
    assert_eq!(me.int("waiting")?, 1);
    let list = team.shop.ask(&approver, "approvals", "{}")?;
    let row = &list.arr("rows")?[0];
    assert_eq!(row.str("person")?, "갑회사 구매자");
    assert_eq!(row.get("may_decide"), Some(&Json::from(true)));
    let one = team.shop.ask(
        &approver,
        "approvals/one",
        &format!(r#"{{"cart":"{cart}"}}"#),
    )?;
    assert_eq!(one.dec("total")?, dec("105600"));
    assert_eq!(one.arr("lines")?[0].dec("price")?, dec("800"));
    // However often, and by whom: one order.
    let first = team
        .shop
        .ask(&approver, "approvals/accept", &deciding(&cart, &total))?;
    let mark = first.path("/order/mark").unwrap().to_string();
    for side in [&approver, &team.other.clone(), &team.admin.clone()] {
        for _ in 0..30 {
            let again = team
                .shop
                .ask(side, "approvals/accept", &deciding(&cart, &total))?;
            assert_eq!(again.path("/order/mark").unwrap().to_string(), mark);
        }
    }
    let again = team
        .shop
        .ask(&buyer, "orders/new", &placing(&cart, 1, &total))?;
    assert_eq!(again.path("/order/mark").unwrap().to_string(), mark);
    assert_eq!(all_orders(&mut team.shop)?, 1);
    let (person, asker, decider) = (buyer.person, buyer.member, approver.member);
    team.shop.work(|tx| {
        let id = tx.find(order::MODEL, Domain::All)?.unwrap();
        assert_eq!(tx.text(order::MODEL, id, "state")?, "sent");
        assert_eq!(tx.link(order::MODEL, id, "partner_id")?, Some(person));
        assert_eq!(tx.link(order::MODEL, id, ours::MEMBER)?, Some(asker));
        assert_eq!(tx.link(order::MODEL, id, ours::APPROVER)?, Some(decider));
        Ok(())
    })?;
    // It can't be sent back any more.
    let late = team.shop.ask(
        &approver,
        "approvals/return",
        &format!(r#"{{"cart":"{cart}"}}"#),
    );
    assert!(said(&late).starts_with("409"));
    team.shop.end()
}

#[test]
fn another_price_by_now_makes_no_order_and_is_asked_about_again() -> Res<()> {
    let mut team = team()?;
    let (cart, total) = team.asked(120)?;
    let bolt = team.shop.bolt;
    team.shop.work(|tx| {
        let rule = field("product_id").eq(bolt).and(field("price").eq(800));
        let rule = tx.find("product.pricelist.item", rule)?.unwrap();
        tx.set("product.pricelist.item", rule, "price", dec("810"))
    })?;
    let approver = team.approver.clone();
    let told = team
        .shop
        .ask(&approver, "approvals/accept", &deciding(&cart, &total))?;
    assert_eq!(told.dec("changed")?, dec("106920"));
    assert!(told.get("order").is_none());
    assert_eq!(all_orders(&mut team.shop)?, 0);
    let told = team
        .shop
        .ask(&approver, "approvals/accept", &deciding(&cart, "106920"))?;
    assert!(told.get("order").is_some());
    assert_eq!(all_orders(&mut team.shop)?, 1);
    team.shop.end()
}

#[test]
fn nobody_goes_around_the_yes() -> Res<()> {
    let mut team = team()?;
    let (buyer, mark) = (team.buyer.clone(), team.shop.mark.clone());
    let (cart, total) = team.shop.cart(&buyer, &mark, 1)?;
    // Not alone, and it says so.
    let one = format!(r#"{{"cart":"{cart}"}}"#);
    let sum = team.shop.ask(&buyer, "cart/total", &one)?;
    assert_eq!(sum.get("alone"), Some(&Json::from(false)));
    let direct = team
        .shop
        .ask(&buyer, "orders/new", &placing(&cart, 1, &total));
    assert!(said(&direct).starts_with("409"), "{}", said(&direct));
    team.shop
        .ask(&buyer, "approvals/ask", &placing(&cart, 1, &total))?;
    // While it waits it is neither ordered nor changed, and whoever has asked doesn't decide.
    let change = format!(r#"{{"cart":"{cart}","lines":[{{"mark":"{mark}","quantity":999}}]}}"#);
    for (path, body) in [
        ("orders/new", placing(&cart, 1, &total)),
        ("cart", change),
        ("approvals/ask", placing(&cart, 1, &total)),
    ] {
        let told = said(&team.shop.ask(&buyer, path, &body));
        assert!(told.starts_with("409"), "{path}: {told}");
    }
    for path in ["approvals/accept", "approvals/return"] {
        let told = said(&team.shop.ask(&buyer, path, &deciding(&cart, &total)));
        assert!(told.starts_with("403"), "{path}: {told}");
        let told = said(
            &team
                .shop
                .ask(&team.viewer.clone(), path, &deciding(&cart, &total)),
        );
        assert!(told.starts_with("403"), "{path}: {told}");
        // To another customer there is no such cart.
        let eul = team.shop.eul.clone();
        team.shop
            .work(|tx| tx.set(member::MODEL, eul.member, "role", member::ADMIN))?;
        let told = said(&team.shop.ask(&eul, path, &deciding(&cart, &total)));
        assert!(told.starts_with("404"), "{path}: {told}");
    }
    assert_eq!(all_orders(&mut team.shop)?, 0);
    team.shop.end()
}

#[test]
fn whoever_asks_does_not_decide_unless_their_company_wants_it() -> Res<()> {
    let mut team = team()?;
    let (approver, mark) = (team.approver.clone(), team.shop.mark.clone());
    team.shop
        .work(|tx| tx.set(member::MODEL, approver.member, member::ALONE, member::NEVER))?;
    let (cart, total) = team.shop.cart(&approver, &mark, 5)?;
    team.shop
        .ask(&approver, "approvals/ask", &placing(&cart, 1, &total))?;
    assert_eq!(team.shop.ask(&approver, "me", "{}")?.int("waiting")?, 0);
    let own = team
        .shop
        .ask(&approver, "approvals/accept", &deciding(&cart, &total));
    assert!(said(&own).starts_with("403"));
    assert_eq!(all_orders(&mut team.shop)?, 0);
    let admin = team.admin.clone();
    team.shop
        .ask(&admin, "people/rule", r#"{"own_approval":true}"#)?;
    let own = team
        .shop
        .ask(&approver, "approvals/accept", &deciding(&cart, &total))?;
    assert!(own.get("order").is_some());
    assert_eq!(all_orders(&mut team.shop)?, 1);
    team.shop.end()
}

#[test]
fn the_limit_counts_what_an_order_comes_to_with_its_taxes() -> Res<()> {
    let mut team = team()?;
    let (buyer, mark) = (team.buyer.clone(), team.shop.mark.clone());
    for (limit, goes) in [("105599", false), ("105600", true)] {
        team.shop.work(|tx| {
            let vals = vals! { member::ALONE => member::UP_TO, member::ALONE_LIMIT => dec(limit) };
            tx.write(member::MODEL, &[buyer.member], vals)
        })?;
        let (cart, total) = team.shop.cart(&buyer, &mark, 120)?;
        let sum = team
            .shop
            .ask(&buyer, "cart/total", &format!(r#"{{"cart":"{cart}"}}"#))?;
        assert_eq!(sum.get("alone"), Some(&Json::from(goes)));
        let told = said(
            &team
                .shop
                .ask(&buyer, "orders/new", &placing(&cart, 1, &total)),
        );
        assert_eq!(told.starts_with("200"), goes, "{told}");
    }
    // No limit is none of nothing.
    let none = team.shop.work(|tx| {
        let vals = vals! { member::ALONE => member::UP_TO, member::ALONE_LIMIT => dec("0") };
        tx.write(member::MODEL, &[buyer.member], vals)
    });
    assert!(said(&none.map(|()| Json::Null)).starts_with("422"));
    assert_eq!(all_orders(&mut team.shop)?, 1);
    team.shop.end()
}

#[test]
fn what_was_sent_back_or_taken_back_is_a_cart_again() -> Res<()> {
    let mut team = team()?;
    let (buyer, approver) = (team.buyer.clone(), team.approver.clone());
    let (cart, total) = team.asked(120)?;
    let body = format!(r#"{{"cart":"{cart}","words":"100개면 됩니다"}}"#);
    team.shop.ask(&approver, "approvals/return", &body)?;
    let told = said(
        &team
            .shop
            .ask(&approver, "approvals/accept", &deciding(&cart, &total)),
    );
    assert!(told.starts_with("409"), "{told}");
    let list = team.shop.ask(&buyer, "approvals", "{}")?.to_string();
    assert!(
        list.contains("돌려보냄") && list.contains("100개면 됩니다") && list.contains("갑 승인자"),
        "{list}"
    );
    let mark = team.shop.mark.clone();
    let body = format!(r#"{{"cart":"{cart}","lines":[{{"mark":"{mark}","quantity":100}}]}}"#);
    assert_eq!(team.shop.ask(&buyer, "cart", &body)?.int("version")?, 2);
    // The version that the approver has seen is another one.
    let sum = team
        .shop
        .ask(&buyer, "cart/total", &format!(r#"{{"cart":"{cart}"}}"#))?;
    let total = sum.str("total")?.to_string();
    team.shop
        .ask(&buyer, "approvals/ask", &placing(&cart, 2, &total))?;
    let told = said(
        &team
            .shop
            .ask(&approver, "approvals/accept", &placing(&cart, 1, &total)),
    );
    assert!(told.starts_with("409"), "{told}");
    team.shop.ask(
        &buyer,
        "approvals/withdraw",
        &format!(r#"{{"cart":"{cart}"}}"#),
    )?;
    let told = said(
        &team
            .shop
            .ask(&approver, "approvals/accept", &placing(&cart, 2, &total)),
    );
    assert!(told.starts_with("404"), "{told}");
    assert_eq!(
        team.shop
            .ask(&approver, "approvals", "{}")?
            .arr("rows")?
            .len(),
        0
    );
    assert_eq!(all_orders(&mut team.shop)?, 0);
    team.shop.end()
}

/// Whoever decides has one page open while the cart is taken back and asked about again with another reference.
#[test]
fn a_yes_is_to_what_was_shown() -> Res<()> {
    for by_return in [false, true] {
        let mut team = team()?;
        let (buyer, approver) = (team.buyer.clone(), team.approver.clone());
        let (cart, total) = team.asked(120)?;
        let of = format!(r#"{{"cart":"{cart}"}}"#);
        let shown = team.shop.ask(&approver, "approvals/one", &of)?;
        let seen = placing(&cart, shown.int("version")?, &total);
        if by_return {
            team.shop.ask(&approver, "approvals/return", &of)?;
        }
        team.shop.ask(&buyer, "approvals/withdraw", &of)?;
        let other = seen.replacen('{', r#"{"words":"다른 까닭","#, 1);
        team.shop.ask(&buyer, "approvals/ask", &other)?;
        let no = said(&team.shop.ask(&approver, "approvals/accept", &seen));
        assert!(no.starts_with("409"), "{no}");
        assert_eq!(all_orders(&mut team.shop)?, 0);
        let shown = team.shop.ask(&approver, "approvals/one", &of)?;
        let seen = placing(&cart, shown.int("version")?, &total);
        let made = team.shop.ask(&approver, "approvals/accept", &seen)?;
        assert!(made.get("order").is_some());
        team.shop.end()?;
    }
    Ok(())
}

#[test]
fn a_cart_that_waits_is_not_pushed_out() -> Res<()> {
    let mut team = team()?;
    let (buyer, approver, mark) = (
        team.buyer.clone(),
        team.approver.clone(),
        team.shop.mark.clone(),
    );
    let (cart, total) = team.asked(120)?;
    for _ in 0..12 {
        team.shop.cart(&buyer, &mark, 1)?;
    }
    let told = team
        .shop
        .ask(&approver, "approvals/accept", &deciding(&cart, &total))?;
    assert!(told.get("order").is_some());
    team.shop.end()
}

#[test]
fn who_has_left_orders_nothing_and_the_goods_have_to_be_there() -> Res<()> {
    let mut team = team()?;
    let (buyer, approver) = (team.buyer.clone(), team.approver.clone());
    let (cart, total) = team.asked(120)?;
    let one = format!(r#"{{"cart":"{cart}"}}"#);
    team.shop
        .work(|tx| tx.set(member::MODEL, buyer.member, "active", false))?;
    let told = said(
        &team
            .shop
            .ask(&approver, "approvals/accept", &deciding(&cart, &total)),
    );
    assert!(told.starts_with("409"), "{told}");
    let shown = team.shop.ask(&approver, "approvals/one", &one)?;
    assert!(shown.str("problem")?.contains("올린 사람"));
    team.shop
        .work(|tx| tx.set(member::MODEL, buyer.member, "active", true))?;
    let bolt = team.shop.bolt;
    team.shop.work(|tx| {
        let template = tx.link(product::MODEL, bolt, "template_id")?.unwrap();
        tx.set(product::TEMPLATE, template, "can_sell", false)
    })?;
    let told = said(
        &team
            .shop
            .ask(&approver, "approvals/accept", &deciding(&cart, &total)),
    );
    assert!(told.starts_with("409"), "{told}");
    let shown = team.shop.ask(&approver, "approvals/one", &one)?;
    assert!(shown.str("problem")?.contains("팔지 않는"));
    assert!(shown.get("total").is_none());
    assert_eq!(shown.arr("lines")?.len(), 1);
    assert_eq!(all_orders(&mut team.shop)?, 0);
    team.shop.end()
}

#[test]
fn without_anybody_to_say_yes_nothing_waits_forever() -> Res<()> {
    let mut shop = Shop::new()?;
    let (gap, mark) = (shop.gap.clone(), shop.mark.clone());
    shop.work(|tx| tx.set(member::MODEL, gap.member, member::ALONE, member::NEVER))?;
    let (cart, total) = shop.cart(&gap, &mark, 1)?;
    let told = said(&shop.ask(&gap, "approvals/ask", &placing(&cart, 1, &total)));
    assert!(
        told.starts_with("409") && told.contains("승인할 수 있는"),
        "{told}"
    );
    shop.end()
}

#[test]
fn the_evidence_says_who_has_said_yes() -> Res<()> {
    let mut team = team()?;
    keep_evidence(&mut team.shop)?;
    let (cart, total) = team.asked(120)?;
    let approver = team.approver.clone();
    team.shop
        .ask(&approver, "approvals/accept", &deciding(&cart, &total))?;
    let decider = approver.member;
    team.shop.work(|tx| {
        let made = field("kind").eq("quote");
        let made = tx.find(evidence::MODEL, made)?.unwrap();
        let mark = app_commerce::mark::of(tx, member::MODEL, decider)?;
        let told = Json::parse(&tx.text(evidence::MODEL, made, "text")?)?;
        let by = told.path("/document/accepted_by/mark");
        assert_eq!(by.and_then(Json::as_str), Some(mark.as_str()));
        let signed = tx.search("commerce.signature", field("evidence_id").eq(made))?;
        assert_eq!(signed.len(), 1);
        assert_eq!(
            tx.link("commerce.signature", signed[0], "member_id")?,
            Some(decider)
        );
        Ok(())
    })?;
    team.shop.end()
}
