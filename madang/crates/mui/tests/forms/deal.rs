//! Orders of goods: the module that the tests of forms work with.

use mbase::{Date, Dec, Error, Res};
use mkernel::*;
use mui::place::Place;
use mui::testing::{Browser, open, user};
use mui::*;

pub const MODULE: Module = Module {
    models,
    screens,
    admin: mui::no_screens,
};

const WAYS: [(&str, &str); 2] = [("truck", "화물"), ("post", "택배")];
const STATES: [(&str, &str); 4] = [
    ("draft", "초안"),
    ("open", "확정"),
    ("done", "완료"),
    ("cancel", "취소"),
];

/// Most deliveries never wait.
const DELIVERY_STATES: [(&str, &str); 5] = [
    ("draft", "초안"),
    ("waiting", "대기"),
    ("open", "확정"),
    ("done", "완료"),
    ("cancel", "취소"),
];

fn models(b: &mut Builder) -> Res<()> {
    b.group("deal.clerk", "담당", &["base.user"]);
    b.group("deal.boss", "책임자", &["deal.clerk"]);
    b.group("deal.guest", "손님", &["base.user"]);
    b.model("res.currency", "통화")
        .field("name", text("코드").required())
        .field("symbol", text("기호"))
        .field("rounding", decimal("최소 단위").default(Dec::from(1)))
        .permit("base.user", "r", Domain::All)
        .done()?;
    let sorts = [("trial", "임시 꼬리표"), ("fixed", "정식 꼬리표")];
    b.model("deal.tag", "꼬리표")
        .field("name", text("이름").required())
        .field("sort", choice("종류", &sorts).default("trial"))
        .permit("base.user", "r", Domain::All)
        .permit("deal.clerk", "crud", Domain::All)
        .done()?;
    b.model("deal.partner", "거래처")
        .field("name", text("이름").required())
        .field("terms", text("거래 조건"))
        .field("is_blocked", boolean("거래 중지"))
        .field("parent_id", many2one("본점", "deal.partner"))
        .field("is_secret", boolean("비공개"))
        .field("active", boolean("사용").default(true))
        .order("name")
        .permit("deal.clerk", "crud", field("is_secret").eq(false))
        .permit("deal.boss", "crud", Domain::All)
        .done()?;
    b.model("deal.product", "상품")
        .field("name", text("이름").required())
        .field("price", decimal("값").digits(0))
        .permit("deal.clerk", "crud", Domain::All)
        .done()?;
    orders(b)?;
    lines(b)?;
    b.model("deal.delivery", "출고")
        .field("name", text("번호").required())
        .field("order_id", many2one("주문", "deal.order").required())
        .field("state", choice("상태", &DELIVERY_STATES).default("draft"))
        .field("is_secret", boolean("비공개"))
        .field("way", choice("운송", &WAYS).default("truck"))
        .field("order_total", related("주문 금액", "order_id.total"))
        .permit("deal.clerk", "crud", field("is_secret").eq(false))
        .permit("deal.boss", "crud", Domain::All)
        .done()
}

fn orders(b: &mut Builder) -> Res<()> {
    let is_draft = || field("state").eq("draft");
    b.model("deal.order", "주문")
        .field("name", text("번호").readonly().no_copy())
        .field("title", text("제목").tracked())
        .field(
            "partner_id",
            many2one("거래처", "deal.partner")
                .required()
                .limit_to(field("is_blocked").eq(false)),
        )
        .field(
            "place_id",
            many2one("배송지", "deal.partner").limit_to(field("parent_id").eq(this("partner_id"))),
        )
        .field("terms", text("거래 조건"))
        .field("date", date("날짜").required().default(today()))
        .field("due", datetime("납기"))
        .field("state", choice("상태", &STATES).default("draft").no_copy())
        .field("discount", decimal("할인율").digits(2))
        .field("boxes", integer("상자"))
        .field("is_rush", boolean("급함"))
        .field("reason", text("급한 이유"))
        .field("secret", text("비밀").groups(&["deal.boss"]))
        .field("note", multiline("메모"))
        .field("tag_ids", many2many("꼬리표", "deal.tag"))
        .field(
            "currency_id",
            many2one("통화", "res.currency")
                .required()
                .default_with(won),
        )
        .field("line_ids", one2many("품목", "deal.line", "order_id").copy())
        .field(
            "delivery_ids",
            one2many("출고", "deal.delivery", "order_id"),
        )
        .field(
            "total",
            money("합계", "currency_id")
                .compute(total, &["line_ids.amount", "discount"])
                .stored(),
        )
        .field("active", boolean("사용").default(true))
        .title("name")
        .logged()
        .onchange(&["partner_id"], take_terms)
        .onchange(&["title"], look_at_title)
        .on_create(number)
        .constraint(&["boxes"], check_boxes)
        .constraint(&["date"], check_date)
        .action(Action::new("confirm", "확정", confirm).visible_when(is_draft()))
        .action(Action::new("finish", "완료", finish).visible_when(field("state").eq("open")))
        .action(
            Action::new("cancel", "취소", cancel)
                .visible_when(field("state").eq("draft").or(field("state").eq("open"))),
        )
        .action(Action::new("set_state", "상태 바꾸기", set_state))
        .action(Action::new("hide_me", "숨은 일", confirm))
        .permit("deal.clerk", "crud", Domain::All)
        .permit("deal.guest", "r", Domain::All)
        .restrict("d", is_draft())
        .done()
}

fn lines(b: &mut Builder) -> Res<()> {
    let kinds = [("item", "품목"), ("section", "제목"), ("note", "설명")];
    b.model("deal.line", "주문 품목")
        .field(
            "order_id",
            many2one("주문", "deal.order")
                .required()
                .on_delete_cascade(),
        )
        .field("sequence", integer("순서").default(10))
        .field("kind", choice("종류", &kinds).default("item"))
        .field("product_id", many2one("상품", "deal.product"))
        .field("name", text("내용").required())
        .field("qty", decimal("수량").digits(2).default(1))
        .field("price", decimal("값").digits(2))
        .field("done", decimal("출고 수량").digits(0))
        .field("day", date("날짜"))
        .field(
            "amount",
            money("금액", "order_id.currency_id")
                .compute(amount, &["qty", "price"])
                .stored(),
        )
        .field("cost", decimal("원가").digits(0).groups(&["deal.boss"]))
        .order("sequence, id")
        .onchange(&["product_id"], take_product)
        .permit("deal.clerk", "crud", Domain::All)
        .permit("deal.guest", "r", Domain::All)
        .done()
}

fn won(tx: &mut Tx) -> Res<Value> {
    let found = tx.find("res.currency", field("name").eq("KRW"))?;
    Ok(found.map_or(Value::Null, Value::Ref))
}

fn amount(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let price = tx.dec("deal.line", *id, "price")?;
        let amount = tx.dec("deal.line", *id, "qty")?.mul(price)?;
        tx.assign("deal.line", *id, "amount", amount)?;
    }
    Ok(())
}

fn total(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let lines = tx.links("deal.order", *id, "line_ids")?;
        let sum = tx.sum("deal.line", &lines, "amount")?;
        let discount = tx.dec("deal.order", *id, "discount")?;
        let part = Dec::from_int(100)?
            .sub(discount)?
            .mul(Dec::parse("0.01")?)?;
        tx.assign("deal.order", *id, "total", sum.mul(part)?)?;
    }
    Ok(())
}

/// Whoever chooses a partner gets its terms, whatever was there.
fn take_terms(tx: &mut Tx, id: i64) -> Res<()> {
    let terms = tx.text("deal.order", id, "partner_id.terms")?;
    tx.set("deal.order", id, "terms", terms)
}

/// Odd words in the title make odd things happen.
fn look_at_title(tx: &mut Tx, id: i64) -> Res<()> {
    match tx.text("deal.order", id, "title")?.as_str() {
        "세트" => {
            let line = vals! { "order_id" => id, "name" => "사은품", "sequence" => 99 };
            tx.create("deal.line", line)?;
        }
        "금지" => {
            return Err(Error::Invalid("이 제목은 쓸 수 없습니다.".to_string()));
        }
        "알림" => tx.notice("제목을 확인하십시오."),
        _ => {}
    }
    Ok(())
}

fn take_product(tx: &mut Tx, id: i64) -> Res<()> {
    if tx.link("deal.line", id, "product_id")?.is_none() {
        return Ok(());
    }
    let name = tx.text("deal.line", id, "product_id.name")?;
    let price = tx.dec("deal.line", id, "product_id.price")?;
    tx.write(
        "deal.line",
        &[id],
        vals! { "name" => name, "price" => price },
    )
}

fn number(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let count = tx.count("deal.order", Domain::All)?;
        tx.write(
            "deal.order",
            &[*id],
            vals! { "name" => format!("D{count}") },
        )?;
    }
    Ok(())
}

fn check_boxes(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.int("deal.order", *id, "boxes")? > 100 {
            return Err(Error::Invalid(
                "'상자': 100개까지 실을 수 있습니다.".to_string(),
            ));
        }
    }
    Ok(())
}

/// The lines have a date as well.
fn check_date(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.date("deal.order", *id, "date")? < Some(Date::parse("2000-01-01")?) {
            return Err(Error::Invalid("'날짜'가 너무 이릅니다.".to_string()));
        }
    }
    Ok(())
}

fn confirm(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        if tx.links("deal.order", *id, "line_ids")?.is_empty() {
            return Err(Error::Invalid(
                "품목이 없는 주문은 확정할 수 없습니다.".to_string(),
            ));
        }
    }
    tx.write("deal.order", ids, vals! { "state" => "open" })?;
    Ok(Outcome::Notice("확정했습니다.".to_string()))
}

fn finish(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let boxes = args.dec("boxes")?;
    if boxes.is_negative() {
        return Err(Error::Invalid("상자는 0보다 작을 수 없습니다.".to_string()));
    }
    tx.write(
        "deal.order",
        ids,
        vals! { "state" => "done", "note" => args.text("word") },
    )?;
    for id in ids {
        tx.post("deal.order", *id, &format!("상자 {boxes}개"))?;
    }
    Ok(Outcome::Done)
}

fn cancel(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.write("deal.order", ids, vals! { "state" => "cancel" })?;
    Ok(Outcome::Done)
}

fn set_state(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    tx.write("deal.order", ids, vals! { "state" => args.text("value") })?;
    Ok(Outcome::Done)
}

fn screens(s: &mut Screens) {
    s.stage("deal", "거래", StageIcon::Sale);
    s.tones(
        "deal.order",
        "state",
        &[("open", Tone::Info), ("done", Tone::Good)],
    );
    s.button("deal.order", "finish", Button::new().asks("deal.finish"));
    s.button("deal.order", "cancel", Button::new().danger());
    s.list(ListView::new("deal.order", "주문").stage("deal").columns(&[
        "name",
        "title",
        "partner_id",
        "state",
    ]));
    s.list(
        ListView::new("deal.order", "급한 주문")
            .named("deal.rush")
            .stage("deal")
            .only(field("is_rush").eq(true))
            .defaults(vals! { "is_rush" => true, "title" => "급한 주문" })
            .columns(&["name"]),
    );
    s.list(
        ListView::new("deal.partner", "거래처")
            .stage("deal")
            .columns(&["name"]),
    );
    s.form(order_form());
    s.form(
        FormView::new("deal.partner").section(Section::new("main", "거래처").fields(&[
            "name",
            "terms",
            "is_blocked",
        ])),
    );
    s.form(
        FormView::new("deal.delivery")
            .track("state", &["cancel"])
            .may_skip(&["waiting"])
            .flow_of("order_id")
            .kind("way")
            .section(
                Section::new("main", "출고")
                    .fields(&["name", "order_id", "state"])
                    .item(Item::new("way").once())
                    .fields(&["order_total", "order_id.title"]),
            ),
    );
    s.form(
        FormView::new("deal.tag")
            .kind("sort")
            .section(Section::new("main", "꼬리표").fields(&["name"])),
    );
    s.dialog(
        DialogView::new("deal.finish", "주문을 마칩니다", "deal.order")
            .param(Param::number("boxes", "상자", 0).required())
            .param(Param::text("word", "남길 말"))
            .run("finish", "완료"),
    );
}

fn order_form() -> FormView {
    let is_rush = || field("is_rush").eq(true);
    FormView::new("deal.order")
        .track_with("state", &["cancel"], "set_state")
        .amount("합계", "total")
        .facts(&["partner_id", "date"])
        .next("confirm")
        .next("finish")
        .hide("hide_me")
        .locked_when(field("state").eq("done"))
        .warning_with(Tone::Warn, "급한 주문입니다.", is_rush(), "confirm")
        .step(Step::this("order", "주문"))
        .step(Step::new("delivery", "출고", "delivery_ids"))
        .section(
            Section::new("main", "주문 정보")
                .fields(&["title", "partner_id", "place_id"])
                .item(Item::new("terms").readonly_when(field("state").ne("draft")))
                .fields(&["date", "due", "currency_id"])
                .item(Item::new("discount").suffix("%"))
                .fields(&["boxes", "tag_ids", "is_rush"])
                .item(Item::new("reason").when(is_rush()).required_when(is_rush()))
                .item(Item::new("name").readonly())
                .item(Item::new("secret")),
        )
        .section(
            Section::new("rush", "급한 주문")
                .when(is_rush())
                .fields(&["note"]),
        )
        .lines(
            Lines::new("line_ids", "품목")
                .column(LineField::new("product_id").wide())
                .columns(&["name", "qty"])
                .column(LineField::new("price").readonly_when(field("done").gt(0)))
                .columns(&["day", "cost"])
                .column(LineField::new("done").readonly())
                .column(LineField::new("amount").readonly())
                .sections("kind", "name")
                .sequence("sequence")
                .fixed_when(field("done").gt(0))
                .empty("품목이 없습니다."),
        )
        .totals(Totals::new().total("합계", "total"))
}

/// An installation with people, goods and one order.
pub struct Office {
    pub app: App,
    pub clerk: i64,
    pub boss: i64,
    pub guest: i64,
    pub dollar: i64,
    pub kim: i64,
    pub park: i64,
    pub drill: i64,
    pub order: i64,
}

impl Office {
    pub fn new() -> Res<Office> {
        Office::with(&[MODULE])
    }

    pub fn with(modules: &[Module]) -> Res<Office> {
        let app = open(modules)?;
        let clerk = user(&app, "clerk", &["deal.clerk"])?;
        let boss = user(&app, "boss", &["deal.boss"])?;
        let guest = user(&app, "guest", &["deal.guest"])?;
        let ids = app.run(&Ctx::system(), |tx| {
            let currency = vals! { "name" => "KRW", "symbol" => "₩" };
            tx.create("res.currency", currency)?;
            let cent = Dec::parse("0.01")?;
            let currency = vals! { "name" => "USD", "symbol" => "$", "rounding" => cent };
            let dollar = tx.create("res.currency", currency)?;
            let kim = vals! { "name" => "김가네", "terms" => "현금" };
            let kim = tx.create("deal.partner", kim)?;
            let park = vals! { "name" => "박가네", "terms" => "말일" };
            let park = tx.create("deal.partner", park)?;
            for (name, parent) in [("김가네 창고", kim), ("박가네 창고", park)] {
                let place = vals! { "name" => name, "parent_id" => parent };
                tx.create("deal.partner", place)?;
            }
            let drill = tx.create("deal.product", vals! { "name" => "드릴", "price" => 5000 })?;
            let items = vec![
                Cmd::Create(vals! { "name" => "망치", "price" => 1000, "sequence" => 1 }),
                Cmd::Create(vals! { "name" => "못", "price" => 10, "qty" => 100, "sequence" => 2 }),
            ];
            let order = vals! {
                "title" => "첫 주문",
                "partner_id" => kim,
                "terms" => "현금",
                "line_ids" => items,
            };
            let order = tx.create("deal.order", order)?;
            Ok([dollar, kim, park, drill, order])
        })?;
        let [dollar, kim, park, drill, order] = ids;
        Ok(Office {
            app,
            clerk,
            boss,
            guest,
            dollar,
            kim,
            park,
            drill,
            order,
        })
    }

    pub fn browser(&self) -> Res<Browser<'_>> {
        Browser::of(&self.app, self.clerk)
    }

    /// The order of the office with inputs.
    pub fn editing(&self) -> Res<Browser<'_>> {
        let mut browser = self.browser()?;
        browser.go(&Place::form("deal.order", Some(self.order)))?;
        browser.press("main", "edit", "action", &[])?;
        Ok(browser)
    }

    /// A new order.
    pub fn starting(&self) -> Res<Browser<'_>> {
        let mut browser = self.browser()?;
        browser.go(&Place::list("deal.order"))?;
        browser.press("main", "new", "action", &[])?;
        Ok(browser)
    }

    /// Something that somebody else does meanwhile.
    pub fn meanwhile<T, F: FnOnce(&mut Tx) -> Res<T>>(&self, change: F) -> Res<T> {
        self.app.run(&Ctx::system(), change)
    }

    pub fn value(&self, id: i64, path: &str) -> Res<Value> {
        self.meanwhile(|tx| tx.get("deal.order", id, path))
    }

    pub fn orders(&self) -> Res<Vec<i64>> {
        self.meanwhile(|tx| tx.search("deal.order", Domain::All))
    }

    /// The names of the lines of an order, in their order.
    pub fn names(&self, id: i64) -> Res<Vec<String>> {
        self.meanwhile(|tx| {
            let mut names = Vec::new();
            for line in tx.links("deal.order", id, "line_ids")? {
                names.push(tx.text("deal.line", line, "name")?);
            }
            Ok(names)
        })
    }
}
