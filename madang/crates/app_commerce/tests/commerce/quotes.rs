//! Asking for prices: what the customer sees and when, and that they say yes to exactly what we have answered.

use crate::approvals::{Team, all_orders, team, team_of};
use crate::setup::*;
use app_commerce::{channel, evidence, member, order as ours, quote};
use app_sale::{line, order};
use mbase::{Json, Res};
use mkernel::*;

fn press(tx: &mut Tx, id: i64, name: &str, args: Vals) -> Res<Outcome> {
    tx.run_action(order::MODEL, name, &[id], &args)
}

/// Opens quotations in the channel, and asks for one. Gives its mark and its number.
fn asked(shop: &mut Shop, side: &Side, quantity: i64) -> Res<(String, i64)> {
    let (channel, mark) = (shop.channel, shop.mark.clone());
    shop.work(|tx| tx.set(channel::MODEL, channel, "takes_quotes", true))?;
    let (cart, _) = shop.cart(side, &mark, quantity)?;
    let body = format!(
        r#"{{"cart":"{cart}","version":1,"reference":"RFQ-1","words":"납기도 알려 주십시오"}}"#
    );
    let told = shop.ask(side, "quotes/ask", &body)?;
    let again = shop.ask(side, "quotes/ask", &body)?;
    assert_eq!(told.path("/quote/mark"), again.path("/quote/mark"));
    let mark = told.path("/quote/mark").and_then(Json::as_str).unwrap();
    let id = shop.work(|tx| {
        let asked = Query::new(field(quote::STATE).is_set()).order("id desc");
        Ok(tx.page(order::MODEL, &asked)?[0])
    })?;
    Ok((mark.to_string(), id))
}

fn answer(shop: &mut Shop, id: i64, price: &str, words: &str) -> Res<()> {
    let seller = shop.seller;
    shop.db.run(&Ctx::user(seller), |tx| {
        for line in tx.links(order::MODEL, id, "line_ids")? {
            tx.set(line::MODEL, line, "unit_price", dec(price))?;
        }
        press(tx, id, "answer_quote", vals! { "words" => words }).map(|_| ())
    })
}

fn one(shop: &mut Shop, side: &Side, mark: &str) -> Res<Json> {
    shop.ask(side, "quotes/one", &format!(r#"{{"mark":"{mark}"}}"#))
}

fn yes(mark: &str, seal: &str) -> String {
    format!(r#"{{"mark":"{mark}","seal":"{seal}"}}"#)
}

#[test]
fn a_question_an_answer_and_a_yes_make_one_order() -> Res<()> {
    for mut shop in Shop::each()? {
        let gap = shop.gap.clone();
        let (mark, id) = asked(&mut shop, &gap, 120)?;
        // Before the answer there is no price, and it is no order.
        let told = one(&mut shop, &gap, &mark)?;
        assert!(told.get("total").is_none() && told.get("seal").is_none());
        assert!(!told.to_string().contains("800"), "{told}");
        assert!(told.to_string().contains("납기도 알려 주십시오"));
        assert_eq!(shop.ask(&gap, "orders", "{}")?.arr("rows")?.len(), 0);
        answer(&mut shop, id, "700", "이틀 걸립니다")?;
        let told = one(&mut shop, &gap, &mark)?;
        assert_eq!(told.dec("total")?, dec("92400"));
        assert!(told.to_string().contains("이틀 걸립니다"));
        assert_eq!(told.get("alone"), Some(&Json::from(true)));
        let seal = told.str("seal")?.to_string();
        let first = shop
            .ask(&gap, "quotes/accept", &yes(&mark, &seal))?
            .to_string();
        for _ in 0..50 {
            let again = shop.ask(&gap, "quotes/accept", &yes(&mark, &seal))?;
            assert_eq!(again.to_string(), first);
        }
        assert_eq!(all_orders(&mut shop)?, 1);
        assert_eq!(shop.ask(&gap, "orders", "{}")?.arr("rows")?.len(), 1);
        let seller = shop.seller;
        shop.db.run(&Ctx::user(seller), |tx| {
            assert_eq!(tx.text(order::MODEL, id, "state")?, "sent");
            assert_eq!(tx.dec(order::MODEL, id, ours::SUM)?, dec("92400"));
            // What was said stays on the order.
            assert_eq!(tx.links(order::MODEL, id, "word_ids")?.len(), 2);
            order::confirm(tx, id)
        })?;
        shop.end()?;
    }
    Ok(())
}

#[test]
fn what_changes_after_the_answer_has_to_be_answered_again() -> Res<()> {
    let mut shop = Shop::new()?;
    let gap = shop.gap.clone();
    let (mark, id) = asked(&mut shop, &gap, 120)?;
    answer(&mut shop, id, "700", "")?;
    let seal = one(&mut shop, &gap, &mark)?.str("seal")?.to_string();
    // The same total with other words on it is another offer as well.
    for change in ["price", "note", "until"] {
        shop.work(|tx| match change {
            "price" => {
                let line = tx.links(order::MODEL, id, "line_ids")?[0];
                tx.set(line::MODEL, line, "unit_price", dec("900"))
            }
            "note" => tx.set(order::MODEL, id, "note", "착불입니다"),
            _ => {
                let day = tx.today().add_days(3)?;
                tx.set(order::MODEL, id, "valid_until", day)
            }
        })?;
        let told = one(&mut shop, &gap, &mark)?;
        assert!(told.get("total").is_none(), "{change}: {told}");
        let no = said(&shop.ask(&gap, "quotes/accept", &yes(&mark, &seal)));
        assert!(no.starts_with("409"), "{change}: {no}");
        answer(&mut shop, id, "700", "")?;
        let fresh = one(&mut shop, &gap, &mark)?.str("seal")?.to_string();
        if change != "price" {
            assert_ne!(fresh, seal);
            // Whoever still has the old page hears that it is another one.
            let told = shop.ask(&gap, "quotes/accept", &yes(&mark, &seal))?;
            assert!(told.get("changed").is_some() && told.get("order").is_none());
        }
    }
    assert_eq!(shop.ask(&gap, "orders", "{}")?.arr("rows")?.len(), 0);
    shop.end()
}

#[test]
fn what_changes_after_their_yes_needs_another() -> Res<()> {
    for change in ["price", "quantity"] {
        let mut shop = Shop::new()?;
        let (gap, seller) = (shop.gap.clone(), shop.seller);
        keep_evidence(&mut shop)?;
        let (mark, id) = asked(&mut shop, &gap, 120)?;
        answer(&mut shop, id, "700", "")?;
        let seal = one(&mut shop, &gap, &mark)?.str("seal")?.to_string();
        shop.ask(&gap, "quotes/accept", &yes(&mark, &seal))?;
        // As long as nothing has changed there is nothing to answer, and the yes stays.
        assert!(said(&answer(&mut shop, id, "700", "").map(|()| Json::Null)).starts_with("422"));
        let confirm = |shop: &mut Shop| {
            shop.db
                .run(&Ctx::user(seller), |tx| order::confirm(tx, id))
                .map(|()| Json::Null)
        };
        shop.work(|tx| {
            let line = tx.links(order::MODEL, id, "line_ids")?[0];
            match change {
                "price" => tx.set(line::MODEL, line, "unit_price", dec("900")),
                _ => tx.set(line::MODEL, line, "quantity", dec("200")),
            }
        })?;
        let no = said(&confirm(&mut shop));
        assert!(no.starts_with("422"), "{change}: {no}");
        let told = one(&mut shop, &gap, &mark)?;
        assert!(told.get("total").is_none(), "{change}: {told}");
        assert!(said(&shop.ask(&gap, "quotes/accept", &yes(&mark, &seal))).starts_with("409"));
        answer(&mut shop, id, "720", "")?;
        assert!(said(&confirm(&mut shop)).starts_with("422"));
        let fresh = one(&mut shop, &gap, &mark)?.str("seal")?.to_string();
        shop.ask(&gap, "quotes/accept", &yes(&mark, &fresh))?;
        confirm(&mut shop)?;
        // An order that is made may be changed like any other, and stays theirs.
        shop.work(|tx| {
            let line = tx.links(order::MODEL, id, "line_ids")?[0];
            tx.set(line::MODEL, line, "quantity", dec("250"))
        })?;
        let told = one(&mut shop, &gap, &mark)?;
        assert_eq!(told.path("/quote/is_order"), Some(&Json::from(true)));
        shop.end()?;
    }
    Ok(())
}

#[test]
fn the_cart_of_a_question_tells_no_price_either() -> Res<()> {
    let mut shop = Shop::new()?;
    let (gap, mark) = (shop.gap.clone(), shop.mark.clone());
    let channel = shop.channel;
    shop.work(|tx| tx.set(channel::MODEL, channel, "takes_quotes", true))?;
    let (cart, _) = shop.cart(&gap, &mark, 120)?;
    let body = format!(r#"{{"cart":"{cart}","version":1}}"#);
    shop.ask(&gap, "quotes/ask", &body)?;
    // What we are thinking about while we write the answer.
    let id = shop.work(|tx| {
        let id = tx
            .find(order::MODEL, field(quote::STATE).is_set())?
            .unwrap();
        let line = tx.links(order::MODEL, id, "line_ids")?[0];
        tx.set(line::MODEL, line, "unit_price", dec("611"))?;
        Ok(id)
    })?;
    let found = shop.ask(&gap, "cart/one", &body)?;
    assert!(found.path("/quote/mark").is_some() && found.get("order").is_none());
    assert!(found.path("/quote/total").is_none(), "{found}");
    answer(&mut shop, id, "611", "")?;
    let found = shop.ask(&gap, "cart/one", &body)?;
    assert!(found.path("/quote/total").is_some(), "{found}");
    shop.end()
}

#[test]
fn we_make_no_order_of_it_before_their_yes() -> Res<()> {
    let mut shop = Shop::new()?;
    let (gap, seller) = (shop.gap.clone(), shop.seller);
    let (mark, id) = asked(&mut shop, &gap, 120)?;
    let confirm = |shop: &mut Shop| {
        shop.db
            .run(&Ctx::user(seller), |tx| order::confirm(tx, id))
            .map(|()| Json::Null)
    };
    assert!(said(&confirm(&mut shop)).starts_with("422"));
    answer(&mut shop, id, "700", "")?;
    assert!(said(&confirm(&mut shop)).starts_with("422"));
    // A no ends it, and written again it is a new question.
    shop.ask(
        &gap,
        "quotes/decline",
        &format!(r#"{{"mark":"{mark}","words":"비쌉니다"}}"#),
    )?;
    shop.db.run(&Ctx::user(seller), |tx| {
        assert_eq!(tx.text(order::MODEL, id, "state")?, "cancelled");
        order::reset(tx, id)?;
        assert_eq!(tx.text(order::MODEL, id, quote::STATE)?, quote::ASKED);
        Ok(())
    })?;
    assert!(said(&confirm(&mut shop)).starts_with("422"));
    answer(&mut shop, id, "650", "")?;
    let seal = one(&mut shop, &gap, &mark)?.str("seal")?.to_string();
    shop.ask(&gap, "quotes/accept", &yes(&mark, &seal))?;
    confirm(&mut shop)?;
    // Cancelled and written again, the yes was to something else.
    shop.db.run(&Ctx::user(seller), |tx| {
        order::cancel(tx, id)?;
        order::reset(tx, id)
    })?;
    assert!(said(&confirm(&mut shop)).starts_with("422"));
    shop.end()
}

#[test]
fn an_answer_has_prices_and_a_day_that_has_not_gone() -> Res<()> {
    let mut shop = Shop::new()?;
    let gap = shop.gap.clone();
    let (mark, id) = asked(&mut shop, &gap, 120)?;
    assert!(said(&answer(&mut shop, id, "0", "").map(|()| Json::Null)).starts_with("422"));
    shop.work(|tx| {
        let today = tx.today();
        tx.set(order::MODEL, id, "valid_until", today)
    })?;
    answer(&mut shop, id, "700", "")?;
    let seal = one(&mut shop, &gap, &mark)?.str("seal")?.to_string();
    let tomorrow = shop.db.clock().now().add_secs(24 * 60 * 60)?;
    shop.db.clock().set(tomorrow);
    let told = said(&shop.ask(&gap, "quotes/accept", &yes(&mark, &seal)));
    assert!(told.starts_with("409") && told.contains("기한"), "{told}");
    shop.end()
}

#[test]
fn a_yes_to_a_quotation_needs_the_same_yes_at_their_company() -> Res<()> {
    let Team {
        mut shop,
        buyer,
        approver,
        other,
        ..
    } = team()?;
    keep_evidence(&mut shop)?;
    let (mark, id) = asked(&mut shop, &buyer, 120)?;
    answer(&mut shop, id, "700", "")?;
    let told = one(&mut shop, &buyer, &mark)?;
    assert_eq!(told.get("alone"), Some(&Json::from(false)));
    let seal = told.str("seal")?.to_string();
    let no = said(&shop.ask(&buyer, "quotes/accept", &yes(&mark, &seal)));
    assert!(no.starts_with("409"), "{no}");
    let ask = format!(r#"{{"quote":"{mark}","seal":"{seal}","words":"급합니다"}}"#);
    shop.ask(&buyer, "approvals/ask", &ask)?;
    assert!(said(&shop.ask(&buyer, "approvals/ask", &ask)).starts_with("409"));
    let list = shop.ask(&approver, "approvals", "{}")?;
    let cart = list.arr("rows")?[0].str("cart")?.to_string();
    let accept = |seal: &str| format!(r#"{{"cart":"{cart}","seal":"{seal}"}}"#);
    assert!(said(&shop.ask(&buyer, "approvals/accept", &accept(&seal))).starts_with("403"));
    // We change our answer while it waits.
    answer(&mut shop, id, "720", "")?;
    let told = shop.ask(&approver, "approvals/accept", &accept(&seal))?;
    assert!(told.get("changed").is_some());
    let shown = shop.ask(
        &approver,
        "approvals/one",
        &format!(r#"{{"cart":"{cart}"}}"#),
    )?;
    assert_eq!(shown.dec("total")?, dec("95040"));
    let fresh = shown.str("seal")?.to_string();
    let first = shop.ask(&approver, "approvals/accept", &accept(&fresh))?;
    let again = shop.ask(&other, "approvals/accept", &accept(&fresh))?;
    assert_eq!(first.path("/order/mark"), again.path("/order/mark"));
    assert_eq!(all_orders(&mut shop)?, 1);
    let decider = approver.member;
    shop.work(|tx| {
        assert_eq!(tx.link(order::MODEL, id, ours::APPROVER)?, Some(decider));
        let made = tx.search(evidence::MODEL, field("kind").eq("quote"))?;
        assert_eq!(made.len(), 1);
        Ok(())
    })?;
    shop.end()
}

#[test]
fn nobody_else_hears_of_it() -> Res<()> {
    for shop in Shop::each()? {
        let mut team = team_of(shop)?;
        let (gap, eul) = (team.buyer.clone(), team.shop.eul.clone());
        let (mark, id) = asked(&mut team.shop, &gap, 120)?;
        answer(&mut team.shop, id, "700", "비밀 조건")?;
        let seal = one(&mut team.shop, &gap, &mark)?.str("seal")?.to_string();
        for (path, body) in [
            ("quotes/one", yes(&mark, &seal)),
            ("quotes/accept", yes(&mark, &seal)),
            (
                "quotes/say",
                format!(r#"{{"mark":"{mark}","words":"안녕"}}"#),
            ),
            ("quotes/decline", format!(r#"{{"mark":"{mark}"}}"#)),
            (
                "approvals/ask",
                format!(r#"{{"quote":"{mark}","seal":"{seal}"}}"#),
            ),
            ("orders/one", format!(r#"{{"mark":"{mark}"}}"#)),
            ("orders/again", format!(r#"{{"mark":"{mark}"}}"#)),
        ] {
            let told = said(&team.shop.ask(&eul, path, &body));
            // The one without anybody who could approve hears that first.
            assert!(
                told.starts_with("404") || (path == "approvals/ask" && told.starts_with("409")),
                "{path}: {told}"
            );
        }
        assert_eq!(team.shop.ask(&eul, "quotes", "{}")?.arr("rows")?.len(), 0);
        assert!(said(&team.shop.ask(&team.viewer.clone(), "quotes", "{}")).starts_with("403"));
        team.shop.end()?;
    }
    Ok(())
}

#[test]
fn a_site_that_takes_no_quotations_says_so() -> Res<()> {
    let mut shop = Shop::new()?;
    let (gap, mark) = (shop.gap.clone(), shop.mark.clone());
    assert_eq!(
        shop.ask(&gap, "me", "{}")?.get("quotes"),
        Some(&Json::from(false))
    );
    let (cart, _) = shop.cart(&gap, &mark, 1)?;
    let told = said(&shop.ask(
        &gap,
        "quotes/ask",
        &format!(r#"{{"cart":"{cart}","version":1}}"#),
    ));
    assert!(told.starts_with("409"), "{told}");
    // And a cart that was asked about is no order, however it is sent.
    let (_, _) = asked(&mut shop, &gap, 5)?;
    shop.work(|tx| tx.set(member::MODEL, gap.member, "sees_prices", true))?;
    assert_eq!(shop.ask(&gap, "orders", "{}")?.arr("rows")?.len(), 0);
    shop.end()
}
