//! The front against something that answers like Madang at its port for customers.

#[cfg(test)]
mod stand;

use mbase::{Json, Res};
use mhttp::{Method, Request, Response};
use mshop::config::{Config, Wish, read};
use mshop::screens::check;
use stand::{Stand, act, arrive};

#[cfg(test)]
fn words(text: &str) -> Vec<String> {
    text.split(' ').map(str::to_string).collect()
}

#[cfg(test)]
fn config(text: &str) -> Config {
    match read(&words(text)) {
        Ok(Wish::Serve(config)) => config,
        other => panic!("{text}: {other:?}"),
    }
}

#[test]
fn options() {
    let plain = config("--port=0 --madang-port 8903 --code 0a1b");
    assert_eq!(plain.code, "0a1b");
    assert_eq!((plain.port, plain.madang, plain.host), (0, 8903, None));
    let site = config("--code 1 --site https://Shop.example.com/");
    assert_eq!(site.host.as_deref(), Some("shop.example.com"));
    assert!(site.is_https);
    assert!(!config("--code 1 --site http://shop.test:8080").is_https);
    for bad in [
        "--prot 1",
        "--port",
        "--port 99999",
        "--site shop.example.com",
        "--site https://a/b",
        "--site https://",
        "--face no/such/folder",
        "--code a-b",
        "--code a\r\nX:1",
    ] {
        assert!(read(&words(&format!("--code 1 {bad}"))).is_err(), "{bad}");
    }
    assert!(read(&words("--port 0")).is_err());
}

#[test]
fn the_screens_that_come_with_it_are_good_and_a_wrong_one_is_named() -> Res<()> {
    Stand::new(Some("../../web/shop/example"))?;
    let text = std::fs::read_to_string("../../shop/catalog.json")?;
    let catalog = Json::parse(&text)?;
    let root = r#"{"id":"root","component":"Column","children":["a"]}"#;
    for (parts, why) in [
        (root.to_string(), "'a'"),
        (
            format!(r#"{root},{{"id":"a","component":"Shlef"}}"#),
            "Shlef",
        ),
        (
            format!(r#"{root},{{"id":"a","component":"Title","txet":"x"}}"#),
            "txet",
        ),
        (
            format!(r#"{root},{{"id":"a","component":"Title"}},{{"id":"b","component":"Title"}}"#),
            "'b'",
        ),
        (
            format!(r#"{root},{{"id":"a","component":"Column","children":["a"]}}"#),
            "둘",
        ),
        (
            format!(
                r#"{root},{{"id":"a","component":"Top","onLeave":{{"event":{{"name":"auth.leave"}}}}}}"#
            ),
            "auth.leave",
        ),
        (r#"{"id":"a","component":"Title"}"#.to_string(), "root"),
    ] {
        let screen = Json::parse(&format!(r#"{{"components":[{parts}]}}"#))?;
        let told = check(&screen, &catalog).unwrap_err();
        assert!(told.contains(why), "{told}");
    }
    Ok(())
}

/// Without somebody's own token nothing goes to Madang, and it has none to go with.
#[test]
fn nobody_without_a_login_gets_anything() -> Res<()> {
    let stand = Stand::new(None)?;
    for place in [
        "goods", "basket", "orders", "order/m1", "invoices", "account",
    ] {
        let told = stand.ask(
            "",
            &act("nav.open", &format!(r#"{{"location":"{place}"}}"#)),
        );
        assert!(told.has("\"Login\""), "{place}");
    }
    for name in ["order.send", "form.change", "list.query", "auth.password"] {
        let told = stand.ask("", &act(name, "{}"));
        assert!(told.has("\"Login\""), "{name}: {}", told.body);
    }
    assert_eq!(stand.calls(), Vec::<String>::new());
    // A made-up cookie is only as good as Madang says.
    let told = stand.ask("madang_shop=madang_x", &arrive("goods"));
    assert!(told.has("\"Login\""));
    assert!(told.cookie.contains("Max-Age=0"));
    for cookie in ["madang_shop=a b", "madang_shop=a\u{1}b", "other=good"] {
        assert!(stand.ask(cookie, &arrive("goods")).has("\"Login\""));
    }
    // Nothing else is open.
    for (method, path) in [
        (Method::Post, "/commerce/orders"),
        (Method::Post, "/shop/orders"),
        (Method::Get, "/a2ui"),
        (Method::Post, "/api/out/take"),
    ] {
        assert_eq!(
            stand
                .site
                .answer(&Request::new(method, path, "{}"))
                .status(),
            404
        );
    }
    Ok(())
}

#[test]
fn the_token_stays_in_the_cookie() -> Res<()> {
    let stand = Stand::new(None)?;
    let told = stand.login();
    assert!(!told.body.contains("tok_"), "{}", told.body);
    assert_eq!(
        told.cookie,
        "madang_shop=tok_buyer; Path=/; HttpOnly; SameSite=Strict; Max-Age=86400"
    );
    let wrong = stand.ask("", &act("auth.login", r#"{"email":"a","password":"no"}"#));
    assert!(wrong.has("맞지 않습니다") && wrong.cookie.is_empty());
    let left = stand.ask("madang_shop=tok_buyer", &act("auth.logout", "{}"));
    assert!(left.has("\"Login\"") && left.cookie.contains("Max-Age=0"));
    Ok(())
}

/// The address of a guesser is what our proxy says, not what they say themselves.
#[test]
fn behind_a_proxy_only_its_word_counts() -> Res<()> {
    let from = |options: &str, name: &str| -> Res<(String, String)> {
        let stand = Stand::with(options)?;
        let mut request = Request::new(
            Method::Post,
            "/a2ui",
            &act("auth.login", r#"{"email":"a","password":"yes"}"#),
        );
        request
            .headers
            .add("X-Forwarded-For", "192.0.2.9, 198.51.100.7");
        let response: Response = stand.site.answer(&request);
        let cookie = response.header_value("Set-Cookie").unwrap_or_default();
        assert!(cookie.starts_with(name), "{cookie}");
        Ok((stand.said("login", "from"), cookie.to_string()))
    };
    assert_eq!(from("--port 0", "madang_shop=")?.0, "127.0.0.1");
    let (address, cookie) = from("--site https://shop.test", "__Host-madang_shop=")?;
    assert_eq!(address, "198.51.100.7");
    assert!(cookie.ends_with("; Secure"));
    Ok(())
}

const BASKET: &str = r#"[{"mark":"p1","name":"볼트","unit":"개","quantity":"120"}]"#;

fn at_basket(cart: &str, basket: &str) -> String {
    format!(
        r#"{{"messages":[{{"action":{{"name":"nav.open","context":{{"location":"basket"}}}}}}],
            "metadata":{{"kept":{{"basket":{basket},"cart":"{cart}","owner":"갑\n김구매"}}}}}}"#
    )
}

#[test]
fn a_lost_answer_is_found_again() -> Res<()> {
    let stand = Stand::new(None)?;
    let me = "madang_shop=tok_buyer";
    let told = stand.ask(me, &at_basket("", BASKET));
    assert!(
        told.has("\"cart\":\"c1\"") && told.has("105600"),
        "{}",
        told.body
    );
    let send = r#"{"cart":"c1","version":1,"total":"105600","reference":"PO-1"}"#;
    // The order is made and its answer never comes.
    assert!(stand.ask(me, &act("order.send", send)).has("order/o1"));
    let told = stand.ask(me, &at_basket("c1", BASKET));
    assert!(
        told.has("order/o1") && told.has("이미 들어와"),
        "{}",
        told.body
    );
    assert!(told.has("\"basket\":[]") && told.has("\"cart\":\"\""));
    // With more in the basket by now, nothing is thrown away.
    let more = BASKET.replace("120", "130");
    let told = stand.ask(me, &at_basket("c1", &more));
    assert!(told.has("order/o1") && told.has("\"quantity\":\"130\""));
    // A cart that isn't theirs is as good as none.
    assert!(stand.ask(me, &at_basket("c9", BASKET)).has("105600"));
    Ok(())
}

#[test]
fn a_cart_that_waits_for_a_yes_leaves_the_basket_and_comes_back() -> Res<()> {
    let stand = Stand::new(None)?;
    let me = "madang_shop=tok_buyer";
    let ask = r#"{"cart":"c1","version":1,"total":"105600","reference":"","words":"급함"}"#;
    assert!(
        stand
            .ask(me, &act("order.ask", ask))
            .has("승인을 올렸습니다")
    );
    assert_eq!(stand.said("approvals/ask", "words"), "급함");
    // The answer never came, so the browser still has all of it.
    let told = stand.ask(me, &at_basket("c1", BASKET));
    assert!(
        told.has("approval/c1") && told.has("이미 승인을 기다립니다") && told.has("\"basket\":[]"),
        "{}",
        told.body
    );
    let told = stand.ask(me, &act("approval.back", r#"{"cart":"c1","quote":""}"#));
    assert!(
        told.has("\"quantity\":\"120\"") && told.has("\"location\":\"basket\""),
        "{}",
        told.body
    );
    Ok(())
}

#[test]
fn a_yes_to_another_total_shows_the_new_one() -> Res<()> {
    let stand = Stand::new(None)?;
    let me = "madang_shop=tok_buyer";
    let yes = |total: &str| {
        let context = format!(r#"{{"cart":"c1","version":1,"total":"{total}","seal":null}}"#);
        act("approval.accept", &context)
    };
    let told = stand.ask(me, &yes("1"));
    assert!(
        told.has("approval/c1") && told.has("바뀌어"),
        "{}",
        told.body
    );
    assert!(stand.ask(me, &yes("105600")).has("order/o1"));
    // Who manages nobody has no such page.
    let told = stand.ask(me, &arrive("people"));
    assert!(told.has("\"location\":\"goods\""));
    assert!(!stand.calls().contains(&"people".to_string()));
    Ok(())
}

#[test]
fn what_is_ordered_again_comes_beside_what_is_there() -> Res<()> {
    let stand = Stand::new(None)?;
    let body = at_basket("", BASKET)
        .replace("nav.open", "order.again")
        .replace(r#""location":"basket""#, r#""mark":"o1""#);
    let told = stand.ask("madang_shop=tok_buyer", &body);
    assert!(
        told.has("\"quantity\":\"150\"") && told.has("지금 담을 수 없는 것: 너트"),
        "{}",
        told.body
    );
    Ok(())
}

#[test]
fn another_price_makes_no_order_and_loses_no_word() -> Res<()> {
    let stand = Stand::new(None)?;
    let send = r#"{"cart":"c1","version":1,"total":"1","reference":"PO-1","address":"a1"}"#;
    let body = format!(
        r#"{{"messages":[{{"action":{{"name":"order.send","context":{send}}}}}],
            "metadata":{{"kept":{{"basket":{BASKET},"cart":"c1","owner":"갑\n김구매"}}}}}}"#
    );
    let told = stand.ask("madang_shop=tok_buyer", &body);
    for word in ["금액이 바뀌어", "105600", "PO-1", "\"address\":\"a1\""] {
        assert!(told.has(word), "{word}: {}", told.body);
    }
    Ok(())
}

#[test]
fn somebody_else_at_the_same_browser_has_an_empty_basket() -> Res<()> {
    let stand = Stand::new(None)?;
    let body = at_basket("", BASKET).replace("김구매", "박다른");
    let told = stand.ask("madang_shop=tok_buyer", &body);
    assert!(told.has("\"basket\":[]") && !told.has("볼트"));
    Ok(())
}

#[test]
fn what_can_no_longer_be_bought_is_marked() -> Res<()> {
    let stand = Stand::new(None)?;
    let basket = r#"[{"mark":"p1","name":"볼트","quantity":"1"},{"mark":"p9","name":"너트","quantity":"1"}]"#;
    let told = stand.ask("madang_shop=tok_buyer", &at_basket("", basket));
    assert!(
        told.has("표시한 것을") && told.has(r#""name":"너트","quantity":"1","gone":true"#),
        "{}",
        told.body
    );
    assert!(!told.has(r#""name":"볼트","quantity":"1","gone""#));
    Ok(())
}

#[test]
fn without_madang_the_goods_stay_and_no_order_goes() -> Res<()> {
    let mut stand = Stand::new(None)?;
    let me = "madang_shop=tok_buyer";
    assert!(stand.ask(me, &arrive("goods")).has("\"price\":\"800\""));
    stand.stop();
    // What was said a moment ago still counts. Anything else can't be asked.
    assert!(stand.ask(me, &arrive("goods")).has("볼트"));
    let told = stand.ask(me, &act("list.query", r#"{"text":"트"}"#));
    assert!(
        told.has("볼트") && told.has("\"offline\":true") && !told.has("800"),
        "{}",
        told.body
    );
    let found = stand.ask(me, &act("list.query", r#"{"text":"볼"}"#));
    assert!(found.has("볼트"));
    assert!(
        !stand
            .ask(me, &act("list.query", r#"{"text":"너트"}"#))
            .has("볼트")
    );
    let told = stand.ask(
        me,
        &act("order.send", r#"{"cart":"c1","version":1,"total":"1"}"#),
    );
    assert!(told.has("보낼 수 없습니다"));
    assert!(
        stand
            .ask(me, &at_basket("", BASKET))
            .has("지금은 주문할 수 없습니다")
    );
    // Nobody else gets what this one has seen.
    assert!(!stand.ask("madang_shop=other", &arrive("goods")).has("볼트"));
    Ok(())
}

#[test]
fn who_only_looks_sees_neither_price_nor_basket() -> Res<()> {
    let stand = Stand::new(None)?;
    let me = "madang_shop=viewer";
    let told = stand.ask(me, &arrive("goods"));
    assert!(told.has("\"priced\":false") && told.has("\"buys\":false"));
    assert!(
        stand
            .ask(me, &arrive("basket"))
            .has("\"location\":\"goods\"")
    );
    assert!(
        stand
            .ask(me, &arrive("invoices"))
            .has("\"location\":\"goods\"")
    );
    assert!(
        !stand
            .calls()
            .iter()
            .any(|it| it == "prices" || it == "invoices")
    );
    Ok(())
}

/// Two passwords are checked at a time, and a third one waits here instead of being sent away.
#[test]
fn a_busy_door_is_tried_again_and_an_invitation_goes_once() -> Res<()> {
    let stand = Stand::new(None)?;
    stand.be_busy(2);
    assert!(stand.login().has("\"location\":\"goods\""));
    let told = stand.ask("", &act("auth.join", r#"{"code":"used","password":"x"}"#));
    assert!(told.has("로그인하십시오"));
    assert_eq!(stand.calls().iter().filter(|it| *it == "join").count(), 1);
    Ok(())
}

/// Whoever is logged in may ask for anything, and the questions take room too.
#[test]
fn the_memory_counts_what_it_keeps() {
    let memory = mshop::memory::Memory::default();
    memory.keep("a", "products long", "12345");
    assert_eq!(memory.bytes(), 18);
    memory.keep("a", "products long", "1");
    assert_eq!(memory.bytes(), 14);
    for no in 0..250 {
        memory.keep("a", &format!("products {no:04}"), "1");
    }
    assert_eq!(memory.bytes(), 200 * 14);
    memory.keep("a", &"x".repeat(200_000), "1");
    assert_eq!(memory.bytes(), 200 * 14);
    memory.keep("b", "me", "{}");
    memory.forget("a");
    assert_eq!(memory.bytes(), 4);
    memory.forget("b");
    assert_eq!(memory.bytes(), 0);
}

#[test]
fn evidence_is_read_signed_and_taken_home() -> Res<()> {
    let stand = Stand::new(None)?;
    let me = "madang_shop=tok_buyer";
    assert!(stand.ask(me, &arrive("order/o1")).has("\"kind\":\"주문\""));
    assert!(
        stand
            .ask(me, &act("shipment.receive", r#"{"mark":"s1"}"#))
            .has("\"location\":\"evidence/e1\"")
    );
    let sign = r#"{"mark":"e1","hash":"00","credential":"c","device":"d","client":"c","signature":"s","total":"1"}"#;
    let told = stand.ask(me, &act("evidence.sign", sign));
    assert!(told.has("서명을 보냈습니다"), "{}", told.body);
    assert_eq!(stand.said("evidence/sign", "signature"), "s");
    assert_eq!(stand.said("evidence/sign", "total"), "");
    let key = |password: &str| {
        let key = r#""algorithm":"ES256","public":"p","credential":"c","place":"localhost""#;
        act("key.add", &format!(r#"{{"password":"{password}",{key}}}"#))
    };
    let wrong = stand.ask(me, &key("no"));
    assert!(wrong.has("맞지 않습니다") && !wrong.has("createSurface"));
    assert!(stand.ask(me, &key("yes")).has("\"mark\":\"k1\""));
    assert_eq!(stand.said("keys/new", "from"), "127.0.0.1");
    let file = |cookie: &str, order: &str| {
        let mut request = Request::new(Method::Get, &format!("/evidence/{order}"), "");
        request.headers.add("Cookie", cookie);
        stand.site.answer(&request)
    };
    let told = file(me, "o1");
    assert_eq!(told.status(), 200);
    assert_eq!(
        told.header_value("Content-Disposition"),
        Some("attachment; filename=\"evidence-S-1X1.json\"")
    );
    assert_eq!(told.body(), br#"{"format":"madang-evidence-file/1"}"#);
    assert_eq!(file(me, "o2").status(), 404);
    assert_eq!(file("", "o1").status(), 401);
    // Who sees no prices sees none of it.
    let told = stand.ask("madang_shop=viewer", &arrive("evidence/e1"));
    assert!(told.has("\"location\":\"goods\""));
    Ok(())
}
