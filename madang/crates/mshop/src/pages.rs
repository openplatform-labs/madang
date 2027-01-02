//! What a customer sees. The browser keeps only the basket: it comes with each message and goes back with each screen, and
//! what it comes to is always the word of Madang.

mod deals;

use crate::door::Door;
use crate::screens::Screens;
use crate::upstream::Told;
use mbase::platform::log;
use mbase::{Dec, Error, Json, Res};
use mhttp::{Request, Response};

/// Madang takes as many in one cart.
const MOST: usize = 50;
/// Nobody fills a basket with more by hand.
const TOO_MANY: usize = 200;
const LOST: &str = "지금은 연결되지 않습니다. 잠시 뒤에 다시 하십시오.";
const NOT_SENT: &str = "지금은 주문을 보낼 수 없습니다. 담은 것은 그대로 있습니다. 잠시 뒤에 다시 누르십시오. 여러 번 눌러도 한 번만 주문됩니다.";
const NOT_COUNTED: &str =
    "지금은 주문할 수 없습니다. 담은 것은 그대로 있습니다. 잠시 뒤에 다시 하십시오.";
const SENT: &str = "주문을 보냈습니다. 담당자가 확인합니다.";
const SENT_BEFORE: &str = "이 장바구니의 주문은 이미 들어와 있습니다. 담당자가 확인합니다.";
const SENT_OTHERS: &str = "앞서 보낸 주문이 들어와 있습니다. 장바구니에는 그때 담았던 것도 남아 있으니, 더 주문할 것만 남기십시오.";
const ASKED_BEFORE: &str = "이 장바구니의 견적 요청은 이미 들어와 있습니다.";
const ASKED_OTHERS: &str =
    "앞서 보낸 견적 요청이 들어와 있습니다. 장바구니에는 그때 담았던 것도 남아 있습니다.";
const WAITS_BEFORE: &str = "이 장바구니는 이미 승인을 기다립니다.";
const WAITS_OTHERS: &str =
    "앞서 올린 장바구니가 승인을 기다립니다. 장바구니에는 그때 담았던 것도 남아 있습니다.";
const CHANGED: &str = "금액이 바뀌어 주문하지 않았습니다. 새 금액을 확인하고 다시 주문하십시오.";
const AGREED: &str = "확인을 남겼습니다.";
const SIGNED: &str = "서명을 보냈습니다. 맞는지는 판매자의 증거 프로그램이 따로 확인합니다.";
const RECEIVED: &str = "받았다는 확인을 남겼습니다. 아래가 그 내용입니다.";
const KEY_MADE: &str = "서명할 열쇠를 등록했습니다.";
const KEY_ENDED: &str = "열쇠를 없앴습니다. 전에 한 서명은 그대로 남습니다.";
const UNKNOWN: &str = "더 살 수 없는 상품이 있습니다. 표시한 것을 빼고 다시 하십시오.";

/// What one message leads to.
struct Turn<'a> {
    door: &'a Door,
    screens: &'a Screens,
    request: &'a Request,
    token: String,
    basket: Vec<Json>,
    /// The mark of the cart that the basket is in at Madang. It makes one order at most, so it stays until that is known.
    cart: String,
    /// Whose basket it is.
    owner: String,
    /// The page of goods that they see.
    text: String,
    skip: i64,
    /// Their session has ended.
    is_out: bool,
    cookie: Option<String>,
}

type Data = Vec<(&'static str, Json)>;

/// What they have typed beside the basket.
#[derive(Default)]
struct Wish {
    reference: String,
    address: String,
}

fn obj(fields: Vec<(&str, Json)>) -> Json {
    Json::obj(fields)
}

fn words(text: &str) -> Json {
    Json::from(text)
}

fn nothing() -> Json {
    obj(Vec::new())
}

fn said(json: &Json, name: &str) -> String {
    let text = json.get(name).and_then(Json::as_str);
    text.unwrap_or_default().to_string()
}

fn flag(json: &Json, name: &str) -> bool {
    json.get(name).and_then(Json::as_bool).unwrap_or_default()
}

fn rows<'a>(json: &'a Json, name: &str) -> &'a [Json] {
    json.get(name).and_then(Json::as_arr).unwrap_or_default()
}

fn part(json: &Json, name: &str) -> Json {
    json.get(name).cloned().unwrap_or(Json::Null)
}

/// What Madang may hear of what a browser has sent.
fn only(context: &Json, names: &[&str]) -> Json {
    let known = names
        .iter()
        .filter_map(|name| Some((*name, context.get(name)?.clone())));
    obj(known.collect())
}

fn message(name: &str, body: Json) -> Json {
    obj(vec![("version", words("1.0")), (name, body)])
}

fn update(path: &str, value: Json) -> Json {
    let body = vec![
        ("surfaceId", words("main")),
        ("path", words(path)),
        ("value", value),
    ];
    message("updateDataModel", obj(body))
}

/// Why Madang has refused, in its own words.
fn why(told: &Told) -> String {
    let text = Json::parse(&told.body).map(|it| said(&it, "error"));
    match text {
        Ok(text) if !text.is_empty() => text,
        _ => "지금은 처리하지 못했습니다.".to_string(),
    }
}

fn refuse(text: &str) -> Error {
    Error::Invalid(text.to_string())
}

/// A quantity that is more than nothing.
fn quantity(text: &str) -> Option<Dec> {
    Dec::parse(text).ok().filter(|it| *it > Dec::ZERO)
}

/// At least one: that is the quantity which a price is shown for.
fn line(mark: &str, wanted: &str) -> Json {
    let wanted = quantity(wanted).map_or("1".to_string(), |it| it.to_string());
    obj(vec![("mark", words(mark)), ("quantity", words(&wanted))])
}

/// The same goods, each as often.
fn is_same(one: &[Json], other: &[Json]) -> bool {
    one.len() == other.len()
        && one.iter().all(|line| {
            other.iter().any(|it| {
                said(it, "mark") == said(line, "mark")
                    && quantity(&said(it, "quantity")) == quantity(&said(line, "quantity"))
            })
        })
}

pub fn answer(door: &Door, screens: &Screens, request: &Request) -> Response {
    let Ok(body) = request.json() else {
        return Response::text(422, "요청을 읽을 수 없습니다.");
    };
    // Without a screen it is what the page has kept from before.
    let known = body
        .path("/metadata/a2uiRendererDataModel/surfaces/main")
        .or_else(|| body.path("/metadata/kept"))
        .cloned()
        .unwrap_or(Json::Null);
    let goods = part(&known, "goods");
    let basket = rows(&known, "basket").iter().take(TOO_MANY);
    let mut turn = Turn {
        door,
        screens,
        request,
        token: door.token(request),
        basket: basket.cloned().collect(),
        cart: said(&known, "cart"),
        owner: said(&known, "owner"),
        text: said(&goods, "text"),
        skip: number(&goods, "skip"),
        is_out: false,
        cookie: None,
    };
    let action = body
        .path("/messages/0/action")
        .cloned()
        .unwrap_or(Json::Null);
    let context = action.get("context").cloned().unwrap_or_else(nothing);
    let messages = turn.act(&said(&action, "name"), &context);
    let messages = if turn.is_out {
        turn.cookie = Some(door.cookie("", 0));
        turn.login("login", "")
    } else {
        messages.unwrap_or_else(|error| {
            log("warn", &format!("a2ui: {error}"));
            vec![update("/notice", words(&error.user_message()))]
        })
    };
    let body = obj(vec![("messages", Json::Arr(messages))]);
    let response = Response::json(200, body.to_string());
    match &turn.cookie {
        Some(cookie) => response.header("Set-Cookie", cookie),
        None => response,
    }
}

/// Everything about one order, to keep. Madang looks at whose it is.
pub fn file(door: &Door, request: &Request, order: &str) -> Response {
    let body = obj(vec![("order", words(order))]);
    let told = match door.ask(&door.token(request), "evidence/file", &body) {
        Ok(told) if told.status == 200 => told,
        Ok(told) => return Response::text(told.status, &why(&told)),
        Err(_) => return Response::text(503, LOST),
    };
    let Ok(told) = Json::parse(&told.body) else {
        return Response::text(503, LOST);
    };
    // The name goes into a header, so only what is harmless there is left of it.
    let mut name = said(&told, "name");
    name.retain(|it| it.is_ascii_alphanumeric() || it == '-');
    Response::json(200, part(&told, "file").to_string())
        .header(
            "Content-Disposition",
            &format!("attachment; filename=\"evidence-{name}.json\""),
        )
        .header("Cache-Control", "no-store")
}

fn number(json: &Json, name: &str) -> i64 {
    json.get(name)
        .and_then(Json::as_int)
        .unwrap_or_default()
        .max(0)
}

impl Turn<'_> {
    fn act(&mut self, name: &str, context: &Json) -> Res<Vec<Json>> {
        match name {
            "auth.login" => {
                let who = vec![
                    ("email", words(&said(context, "email"))),
                    ("password", words(&said(context, "password"))),
                ];
                self.enter("login", who)
            }
            "auth.join" => {
                let who = vec![
                    ("code", words(said(context, "code").trim())),
                    ("password", words(&said(context, "password"))),
                ];
                self.enter("join", who)
            }
            "auth.password" => self.new_password(context),
            "auth.logout" => {
                self.cookie = Some(self.door.leave(&self.token));
                // The next one at this browser sees nothing of it.
                self.basket.clear();
                self.cart.clear();
                self.owner.clear();
                Ok(self.login("login", ""))
            }
            "list.query" => {
                let found = self.goods(&said(context, "text"), number(context, "skip"))?;
                Ok(vec![update("/goods", found)])
            }
            // A part hears only of a change of all that it is bound to, so the whole page goes back.
            "form.change" => {
                let found = self.goods(&self.text.clone(), self.skip)?;
                Ok(vec![update("/goods", found)])
            }
            "order.send" => self.send(context),
            "order.ask" => self.ask_for_a_yes(context),
            "order.quote" => self.ask_for_a_quote(context),
            "order.again" => self.order_again(context),
            "approval.accept" => self.accept(context),
            "approval.return" => self.send_back(context),
            "approval.back" => self.take_back(context),
            "quote.accept" => self.accept_quote(context),
            "quote.ask" => self.ask_for_quote(context),
            "quote.say" => self.say(context, false),
            "quote.decline" => self.say(context, true),
            "people.save" => self.save_person(context),
            "people.invite" => self.invite(context),
            "people.rule" => self.rule(context),
            "shipment.receive" => {
                let told = self.ask("shipments/receive", &only(context, &["mark"]))?;
                let made = told.path("/evidence/mark").and_then(Json::as_str);
                let place = format!("evidence/{}", made.unwrap_or_default());
                self.open(&place, &Wish::default(), RECEIVED)
            }
            "evidence.sign" => {
                let parts = [
                    "mark",
                    "hash",
                    "credential",
                    "device",
                    "client",
                    "signature",
                ];
                self.ask("evidence/sign", &only(context, &parts))?;
                let place = format!("evidence/{}", said(context, "mark"));
                let news = if said(context, "credential").is_empty() {
                    AGREED
                } else {
                    SIGNED
                };
                self.open(&place, &Wish::default(), news)
            }
            "key.add" => self.new_key(context),
            "key.end" => {
                self.ask("keys/end", &only(context, &["mark"]))?;
                self.open("account", &Wish::default(), KEY_ENDED)
            }
            "nav.open" => self.open(&said(context, "location"), &wish(context), ""),
            _ => self.open("goods", &Wish::default(), ""),
        }
    }

    fn enter(&mut self, path: &str, who: Vec<(&str, Json)>) -> Res<Vec<Json>> {
        let Ok(found) = self.door.enter(self.request, path, who) else {
            return Ok(vec![update("/error", words(LOST))]);
        };
        match found {
            Ok(entered) => {
                self.token = entered.token;
                self.cookie = Some(entered.cookie);
                self.open("goods", &Wish::default(), "")
            }
            Err(told) => {
                let mut text = why(&told);
                if path == "join" && told.status == 401 {
                    text.push_str(" 방금 비밀번호를 정했다면 그 비밀번호로 로그인하십시오.");
                }
                Ok(vec![update("/error", words(&text))])
            }
        }
    }

    fn new_password(&mut self, context: &Json) -> Res<Vec<Json>> {
        let both = vec![("old", part(context, "old")), ("new", part(context, "new"))];
        let told = self
            .door
            .with_password(self.request, &self.token, "password", both);
        let text = match told {
            Ok(told) if told.status == 200 => {
                let news = "비밀번호를 바꿨습니다. 다른 곳의 로그인은 끝났습니다.";
                return self.open("account", &Wish::default(), news);
            }
            Ok(told) if told.status == 401 => {
                self.is_out = true;
                String::new()
            }
            Ok(told) => why(&told),
            Err(_) => {
                "바꾸었는지 확인하지 못했습니다. 로그아웃한 뒤 새 비밀번호로 로그인해 보십시오."
                    .to_string()
            }
        };
        Ok(vec![update("/error", words(&text))])
    }

    fn new_key(&mut self, context: &Json) -> Res<Vec<Json>> {
        let names = ["password", "algorithm", "public", "credential", "place"];
        let all = names.iter().map(|name| (*name, part(context, name)));
        let told = self
            .door
            .with_password(self.request, &self.token, "keys/new", all.collect())
            .map_err(|_| refuse(LOST))?;
        match told.status {
            200 => self.open("account", &Wish::default(), KEY_MADE),
            401 => {
                self.is_out = true;
                Ok(Vec::new())
            }
            _ => Err(refuse(&why(&told))),
        }
    }

    fn login(&self, name: &str, error: &str) -> Vec<Json> {
        self.screen(name, vec![("error", words(error))])
    }

    fn told(&mut self, path: &str, body: &Json) -> Res<Told> {
        let told = self.door.ask(&self.token, path, body);
        let told = told.map_err(|_| refuse(LOST))?;
        self.is_out |= told.status == 401;
        Ok(told)
    }

    /// What Madang refuses is an error with its words.
    fn ask(&mut self, path: &str, body: &Json) -> Res<Json> {
        let told = self.told(path, body)?;
        if told.status == 200 {
            Json::parse(&told.body)
        } else {
            Err(refuse(&why(&told)))
        }
    }

    /// The screen at `location`: its name, and after `/` which one or how many to skip.
    fn open(&mut self, location: &str, wish: &Wish, news: &str) -> Res<Vec<Json>> {
        let (name, rest) = location.split_once('/').unwrap_or((location, ""));
        if self.token.is_empty() {
            let name = if name == "join" { "join" } else { "login" };
            return Ok(self.login(name, ""));
        }
        if name == "approvals" {
            self.door.look_again(&self.token);
        }
        let me = match self.ask("me", &nothing()) {
            Ok(me) => me,
            Err(error) => return Ok(self.login("login", &error.user_message())),
        };
        let owner = format!("{}\n{}", said(&me, "company"), said(&me, "name"));
        if self.owner != owner {
            if !self.owner.is_empty() {
                self.basket.clear();
                self.cart.clear();
            }
            self.owner = owner;
        }
        let name = match name {
            "basket" if flag(&me, "buys") => "basket",
            "invoices" if flag(&me, "sees_prices") => "invoices",
            "orders" => "orders",
            "order" => "order",
            "evidence" if flag(&me, "sees_prices") => "evidence",
            "shipments" => "shipments",
            "account" => "account",
            "approvals" if flag(&me, "buys") => "approvals",
            "approval" if flag(&me, "buys") => "approval",
            "quotes" if flag(&me, "buys") => "quotes",
            "quote" if flag(&me, "buys") => "quote",
            "people" if flag(&me, "manages") => "people",
            _ => "goods",
        };
        let skip = rest.parse::<i64>().unwrap_or_default().max(0);
        let skipping = obj(vec![("skip", Json::from(skip))]);
        let found: Res<Data> = match name {
            "basket" => match self.basket(wish) {
                Ok(Ok(data)) => Ok(data),
                Ok(Err((order, news))) => return self.open(&order, &Wish::default(), news),
                Err(error) => Err(error),
            },
            "orders" | "shipments" | "invoices" | "approvals" | "quotes" => {
                self.ask(name, &skipping).map(|it| {
                    let found = vec![
                        ("rows", part(&it, "rows")),
                        ("more", part(&it, "more")),
                        ("skip", Json::from(skip)),
                    ];
                    vec![("list", obj(found))]
                })
            }
            "order" => self.order(rest, flag(&me, "sees_prices")),
            "evidence" => self
                .ask("evidence/one", &obj(vec![("mark", words(rest))]))
                .map(|it| vec![("evidence", it)]),
            "approval" => self
                .ask("approvals/one", &obj(vec![("cart", words(rest))]))
                .map(|it| vec![("approval", it)]),
            "quote" => self
                .ask("quotes/one", &obj(vec![("mark", words(rest))]))
                .map(|it| vec![("quote", it)]),
            "people" => self
                .ask("people", &nothing())
                .map(|it| vec![("people", it), ("invited", Json::Null)]),
            "account" => {
                let mut data = vec![("error", words(""))];
                if flag(&me, "signs") {
                    // Without them the password can be changed all the same.
                    data.push(("keys", self.ask("keys", &nothing()).unwrap_or(Json::Null)));
                }
                Ok(data)
            }
            _ => self.goods("", 0).map(|it| vec![("goods", it)]),
        };
        let mut data = found.unwrap_or_else(|error| vec![("notice", words(&error.user_message()))]);
        if !data.iter().any(|(name, _)| *name == "notice") {
            data.push(("notice", words(news)));
        }
        let at = match name {
            "order" | "evidence" | "approval" | "quote" => location.to_string(),
            _ if skip > 0 && name != "goods" => format!("{name}/{skip}"),
            _ => name.to_string(),
        };
        data.push(("me", me));
        data.push(("location", words(&at)));
        Ok(self.screen(name, data))
    }

    fn order(&mut self, mark: &str, sees_prices: bool) -> Res<Data> {
        let found = self.ask("orders/one", &obj(vec![("mark", words(mark))]))?;
        let mut data = vec![("order", found)];
        if sees_prices {
            let told = self.ask("evidence", &obj(vec![("order", words(mark))]));
            data.push(("evidence", told.unwrap_or(Json::Null)));
        }
        Ok(data)
    }

    fn screen(&self, name: &str, mut data: Data) -> Vec<Json> {
        data.push(("basket", Json::Arr(self.basket.clone())));
        data.push(("cart", words(&self.cart)));
        data.push(("owner", words(&self.owner)));
        let surface = obj(vec![
            ("surfaceId", words("main")),
            ("catalogId", words(&self.screens.catalog)),
            ("sendDataModel", Json::from(true)),
            ("dataModel", obj(data)),
            ("components", self.screens.parts(name)),
        ]);
        vec![
            message("deleteSurface", obj(vec![("surfaceId", words("main"))])),
            message("createSurface", surface),
        ]
    }

    fn wanted(&self, mark: &str) -> String {
        let line = self.basket.iter().find(|it| said(it, "mark") == mark);
        line.map(|it| said(it, "quantity")).unwrap_or_default()
    }

    /// A page of goods, each with the price at the quantity that is in the basket.
    fn goods(&mut self, text: &str, skip: i64) -> Res<Json> {
        let me = self.ask("me", &nothing())?;
        let sees_prices = flag(&me, "sees_prices");
        let body = obj(vec![("text", words(text)), ("skip", Json::from(skip))]);
        let (found, more, mut is_offline) = match self.door.ask(&self.token, "products", &body) {
            Ok(told) if told.status == 200 => {
                let found = Json::parse(&told.body)?;
                (rows(&found, "rows").to_vec(), flag(&found, "more"), false)
            }
            Ok(told) => {
                self.is_out |= told.status == 401;
                return Err(refuse(&why(&told)));
            }
            // What they have seen before, all on one page.
            Err(_) => (self.door.seen(&self.token, text), false, true),
        };
        let mut prices = Json::Null;
        if sees_prices && !found.is_empty() && !is_offline {
            let marks = found.iter().map(|it| said(it, "mark"));
            let lines = marks.map(|mark| line(&mark, &self.wanted(&mark))).collect();
            let body = obj(vec![("lines", Json::Arr(lines))]);
            // Without an answer there is no price, and the goods are there all the same.
            match self.ask("prices", &body) {
                Ok(told) => prices = told,
                Err(_) => is_offline = true,
            }
        }
        let priced = rows(&prices, "rows");
        let found = found.iter().map(|row| {
            let mark = said(row, "mark");
            let price = priced.iter().find(|it| said(it, "mark") == mark);
            let mut all = row.as_obj().unwrap_or_default().to_vec();
            for name in ["price", "stock"] {
                let value = price.map(|it| said(it, name)).unwrap_or_default();
                all.push((name.to_string(), words(&value)));
            }
            Json::Obj(all)
        });
        Ok(obj(vec![
            ("text", words(text)),
            ("skip", Json::from(skip)),
            ("rows", Json::Arr(found.collect())),
            ("more", Json::from(more)),
            ("currency", words(&said(&prices, "currency"))),
            ("offline", Json::from(is_offline)),
            ("priced", Json::from(sees_prices)),
            ("buys", Json::from(flag(&me, "buys"))),
        ]))
    }

    /// The basket as Madang counts it, or the order that it has become, with a word about it.
    fn basket(&mut self, wish: &Wish) -> Res<Result<Data, (String, &'static str)>> {
        let plain = |news: &str| vec![("sum", Json::Null), ("notice", words(news))];
        if self.basket.is_empty() {
            self.cart.clear();
            return Ok(Ok(vec![("sum", Json::Null)]));
        }
        if self.basket.len() > MOST {
            return Ok(Ok(plain(
                "한 번에 50가지까지 주문할 수 있습니다. 나머지는 빼고 다음에 주문하십시오.",
            )));
        }
        let lines = self.basket.iter();
        let lines = lines.map(|it| line(&said(it, "mark"), &said(it, "quantity")));
        let lines = Json::Arr(lines.collect());
        let body = |cart: &str| {
            let mut all = vec![("lines", lines.clone())];
            if !cart.is_empty() {
                all.push(("cart", words(cart)));
            }
            obj(all)
        };
        let Ok(mut told) = self.told("cart", &body(&self.cart.clone())) else {
            return Ok(Ok(plain(NOT_COUNTED)));
        };
        if told.status == 409 {
            return self.ordered();
        }
        if told.status == 404 && !self.cart.is_empty() {
            self.cart.clear();
            told = self.told("cart", &body(""))?;
        }
        if told.status == 404 {
            self.mark_unknown();
            return Ok(Ok(plain(UNKNOWN)));
        }
        if told.status != 200 {
            return Ok(Ok(plain(&why(&told))));
        }
        self.cart = said(&Json::parse(&told.body)?, "cart");
        let sum = match self.ask("cart/total", &obj(vec![("cart", words(&self.cart))])) {
            Ok(sum) => sum,
            Err(error) => return Ok(Ok(plain(&error.user_message()))),
        };
        let places = self.ask("addresses", &nothing())?;
        let typed = vec![
            ("reference", words(&wish.reference)),
            ("address", words(&wish.address)),
        ];
        Ok(Ok(vec![
            ("sum", sum),
            ("places", part(&places, "rows")),
            ("wish", obj(typed)),
        ]))
    }

    /// The answer to an order or a question got lost, and here it is.
    fn ordered(&mut self) -> Res<Result<Data, (String, &'static str)>> {
        let told = self.ask("cart/one", &obj(vec![("cart", words(&self.cart))]))?;
        let mark = |name: &str| told.path(name).and_then(Json::as_str);
        let (place, same, others) = if let Some(mark) = mark("/order/mark") {
            (format!("order/{mark}"), SENT_BEFORE, SENT_OTHERS)
        } else if let Some(mark) = mark("/quote/mark") {
            (format!("quote/{mark}"), ASKED_BEFORE, ASKED_OTHERS)
        } else if flag(&told, "waits") {
            (
                format!("approval/{}", self.cart),
                WAITS_BEFORE,
                WAITS_OTHERS,
            )
        } else {
            return Err(refuse(LOST));
        };
        self.cart.clear();
        let news = if is_same(&self.basket, rows(&told, "lines")) {
            self.basket.clear();
            same
        } else {
            others
        };
        Ok(Err((place, news)))
    }

    /// Madang says only that something isn't there. Asked one by one, it says what.
    fn mark_unknown(&mut self) {
        for index in 0..self.basket.len() {
            let Some(mark) = self.basket.get(index).map(|it| said(it, "mark")) else {
                continue;
            };
            let body = obj(vec![("lines", Json::Arr(vec![line(&mark, "1")]))]);
            let told = self.told("prices", &body);
            let is_gone = told.is_ok_and(|it| it.status == 404);
            if let Some(Json::Obj(all)) = self.basket.get_mut(index) {
                all.retain(|(name, _)| name != "gone");
                if is_gone {
                    all.push(("gone".to_string(), Json::from(true)));
                }
            }
        }
    }

    fn send(&mut self, context: &Json) -> Res<Vec<Json>> {
        let wish = wish(context);
        let body = cart_of(context, &wish);
        let Ok(told) = self.told("orders/new", &obj(body)) else {
            return Ok(vec![update("/notice", words(NOT_SENT))]);
        };
        let found = Json::parse(&told.body).unwrap_or(Json::Null);
        if let Some(order) = found.get("order") {
            let place = format!("order/{}", said(order, "mark"));
            self.empty();
            return self.open(&place, &Wish::default(), SENT);
        }
        if found.get("changed").is_some() {
            return self.open("basket", &wish, CHANGED);
        }
        self.not_sent(&told, &wish)
    }

    fn not_sent(&mut self, told: &Told, wish: &Wish) -> Res<Vec<Json>> {
        let why = why(told);
        match told.status {
            // The cart is another by now, so they look at it again.
            404 | 409 => self.open("basket", wish, &why),
            503 => Ok(vec![update("/notice", words(NOT_SENT))]),
            _ => Ok(vec![update("/notice", words(&why))]),
        }
    }

    fn empty(&mut self) {
        self.basket.clear();
        self.cart.clear();
    }
}

/// The cart as they have seen it.
fn cart_of(context: &Json, wish: &Wish) -> Vec<(&'static str, Json)> {
    let mut body = vec![
        ("cart", part(context, "cart")),
        ("version", part(context, "version")),
        ("total", part(context, "total")),
        ("reference", words(&wish.reference)),
    ];
    if !wish.address.is_empty() {
        body.push(("address", words(&wish.address)));
    }
    body
}

fn wish(context: &Json) -> Wish {
    Wish {
        reference: said(context, "reference"),
        address: said(context, "address"),
    }
}
