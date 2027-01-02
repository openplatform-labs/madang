//! What goes on between two companies before there is an order: a yes at their own company, a quotation, and who may do what.

use super::{
    CHANGED, LOST, MOST, NOT_SENT, Turn, Wish, cart_of, flag, nothing, obj, only, part, quantity,
    refuse, rows, said, update, why, wish, words,
};
use mbase::{Json, Res};

const WAITS: &str = "승인을 올렸습니다. 승인되면 주문이 들어갑니다.";
const AGREED: &str = "승인했습니다. 주문이 들어갔습니다.";
const RETURNED: &str = "돌려보냈습니다.";
const TAKEN: &str = "장바구니에 다시 담았습니다.";
const CHANGED_HERE: &str =
    "그 사이에 금액이나 내용이 바뀌어 처리하지 않았습니다. 아래를 다시 확인하십시오.";
const ASKED: &str = "견적을 요청했습니다. 담당자가 답하면 여기에 보입니다.";
const ORDERED: &str = "견적을 수락했습니다. 주문이 들어갔습니다.";
const SAID: &str = "보냈습니다. 담당자가 답하면 여기에 보입니다.";
const DECLINED: &str = "견적을 거절했습니다.";
const SAVED: &str = "저장했습니다.";

impl Turn<'_> {
    /// Opens a page and asks who they are once more, since this has changed what waits.
    fn then(&mut self, place: &str, news: &str) -> Res<Vec<Json>> {
        self.door.look_again(&self.token);
        self.open(place, &Wish::default(), news)
    }

    pub(super) fn ask_for_a_yes(&mut self, context: &Json) -> Res<Vec<Json>> {
        let wish = wish(context);
        let mut body = cart_of(context, &wish);
        body.push(("words", words(&said(context, "words"))));
        let Ok(told) = self.told("approvals/ask", &obj(body)) else {
            return Ok(vec![update("/notice", words(NOT_SENT))]);
        };
        let found = Json::parse(&told.body).unwrap_or(Json::Null);
        if flag(&found, "asked") {
            self.empty();
            return self.then("approvals", WAITS);
        }
        if found.get("changed").is_some() {
            return self.open("basket", &wish, CHANGED);
        }
        self.not_sent(&told, &wish)
    }

    pub(super) fn ask_for_a_quote(&mut self, context: &Json) -> Res<Vec<Json>> {
        let wish = wish(context);
        let mut body = cart_of(context, &wish);
        body.retain(|(name, _)| *name != "total");
        body.push(("words", words(&said(context, "words"))));
        let Ok(told) = self.told("quotes/ask", &obj(body)) else {
            return Ok(vec![update("/notice", words(NOT_SENT))]);
        };
        let found = Json::parse(&told.body).unwrap_or(Json::Null);
        if let Some(quote) = found.get("quote") {
            let place = format!("quote/{}", said(quote, "mark"));
            self.empty();
            return self.open(&place, &Wish::default(), ASKED);
        }
        self.not_sent(&told, &wish)
    }

    /// Puts goods into the basket beside what is there already.
    fn put_in(&mut self, lines: &[Json]) -> Res<()> {
        for line in lines {
            let mark = said(line, "mark");
            let more = quantity(&said(line, "quantity"));
            let known = self.basket.iter().position(|it| said(it, "mark") == mark);
            let at = known.and_then(|at| self.basket.get_mut(at));
            let Some(known) = at else {
                self.basket
                    .push(only(line, &["mark", "name", "unit", "quantity"]));
                continue;
            };
            let now = quantity(&said(known, "quantity")).unwrap_or_default();
            let sum = now.add(more.unwrap_or_default())?;
            if let Json::Obj(all) = known {
                all.retain(|(name, _)| name != "quantity");
                all.push(("quantity".to_string(), words(&sum.to_string())));
            }
        }
        Ok(())
    }

    pub(super) fn order_again(&mut self, context: &Json) -> Res<Vec<Json>> {
        let told = self.ask("orders/again", &only(context, &["mark"]))?;
        self.put_in(rows(&told, "lines"))?;
        let gone: Vec<&str> = rows(&told, "gone")
            .iter()
            .filter_map(Json::as_str)
            .collect();
        let news = if gone.is_empty() {
            "지난 주문의 상품을 담았습니다. 금액은 오늘의 단가입니다.".to_string()
        } else {
            let most = gone.iter().take(MOST).copied().collect::<Vec<&str>>();
            format!(
                "지난 주문의 상품을 담았습니다. 금액은 오늘의 단가입니다. 지금 담을 수 없는 것: {}",
                most.join(", ")
            )
        };
        self.open("basket", &Wish::default(), &news)
    }

    /// `seal` is there for a quotation, `version` and `total` for a cart.
    pub(super) fn accept(&mut self, context: &Json) -> Res<Vec<Json>> {
        let body = only(context, &["cart", "version", "total", "seal"]);
        let place = format!("approval/{}", said(context, "cart"));
        self.decided("approvals/accept", &body, &place, AGREED)
    }

    pub(super) fn accept_quote(&mut self, context: &Json) -> Res<Vec<Json>> {
        let place = format!("quote/{}", said(context, "mark"));
        let body = only(context, &["mark", "seal"]);
        self.decided("quotes/accept", &body, &place, ORDERED)
    }

    /// A yes: the order that there is now, or the same page again with what has changed.
    fn decided(&mut self, path: &str, body: &Json, place: &str, news: &str) -> Res<Vec<Json>> {
        let told = self.told(path, body)?;
        let found = Json::parse(&told.body).unwrap_or(Json::Null);
        if let Some(order) = found.get("order") {
            let order = format!("order/{}", said(order, "mark"));
            return self.then(&order, news);
        }
        if found.get("changed").is_some() {
            return self.then(place, CHANGED_HERE);
        }
        if told.status == 409 {
            return self.then(place, &why(&told));
        }
        Err(refuse(&why(&told)))
    }

    pub(super) fn send_back(&mut self, context: &Json) -> Res<Vec<Json>> {
        self.ask("approvals/return", &only(context, &["cart", "words"]))?;
        self.then("approvals", RETURNED)
    }

    /// What was in it goes back into the basket. A quotation is where it was.
    pub(super) fn take_back(&mut self, context: &Json) -> Res<Vec<Json>> {
        let cart = only(context, &["cart"]);
        self.ask("approvals/withdraw", &cart)?;
        let quote = said(context, "quote");
        if !quote.is_empty() {
            return self.then(&format!("quote/{quote}"), "승인 요청을 거두었습니다.");
        }
        let told = self.ask("cart/one", &cart)?;
        if self.basket.is_empty() {
            self.cart = said(&cart, "cart");
        }
        self.put_in(rows(&told, "lines"))?;
        self.then("basket", TAKEN)
    }

    /// For a quotation that they may not accept alone.
    pub(super) fn ask_for_quote(&mut self, context: &Json) -> Res<Vec<Json>> {
        let mark = said(context, "mark");
        let body = vec![
            ("quote", words(&mark)),
            ("seal", part(context, "seal")),
            ("words", words(&said(context, "words"))),
        ];
        let told = self.ask("approvals/ask", &obj(body))?;
        if flag(&told, "asked") {
            return self.then("approvals", WAITS);
        }
        self.then(&format!("quote/{mark}"), CHANGED_HERE)
    }

    pub(super) fn say(&mut self, context: &Json, is_no: bool) -> Res<Vec<Json>> {
        let (path, news) = if is_no {
            ("quotes/decline", DECLINED)
        } else {
            ("quotes/say", SAID)
        };
        self.ask(path, &only(context, &["mark", "words"]))?;
        self.then(&format!("quote/{}", said(context, "mark")), news)
    }

    pub(super) fn save_person(&mut self, context: &Json) -> Res<Vec<Json>> {
        let names = [
            "mark",
            "name",
            "email",
            "role",
            "sees_prices",
            "alone",
            "limit",
            "active",
        ];
        self.ask("people/save", &only(context, &names))?;
        self.then("people", SAVED)
    }

    pub(super) fn rule(&mut self, context: &Json) -> Res<Vec<Json>> {
        self.ask("people/rule", &only(context, &["own_approval"]))?;
        self.then("people", SAVED)
    }

    /// The code is on this page and nowhere else.
    pub(super) fn invite(&mut self, context: &Json) -> Res<Vec<Json>> {
        let Ok(told) = self.told("people/invite", &only(context, &["mark"])) else {
            return Err(refuse(LOST));
        };
        if told.status != 200 {
            return Err(refuse(&why(&told)));
        }
        let people = self.ask("people", &nothing())?;
        Ok(vec![
            update("/people", people),
            update("/invited", Json::parse(&told.body)?),
            update("/notice", words("")),
        ])
    }
}
