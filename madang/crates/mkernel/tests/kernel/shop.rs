//! A small shop that most tests use.

use mbase::{Clock, Date, DateTime, Dec, Error, Res};
use mkernel::*;

pub fn builder() -> Res<Builder> {
    let mut b = Builder::new();
    register(&mut b)?;
    Ok(b)
}

fn register(b: &mut Builder) -> Res<()> {
    b.group("shop.clerk", "점원", &["base.user"]);
    b.group("shop.manager", "점장", &["shop.clerk"]);
    b.sequence(Sequence::new("shop.order", "주문", "S").padding(4));
    b.sequence(Sequence::new("shop.bill", "청구서", "B/{year}/{month}/").yearly());

    b.model("shop.currency", "통화")
        .field("name", text("코드").required())
        .field("rounding", decimal("최소 단위").default(Dec::from(1)))
        .permit("base.user", "r", Domain::All)
        .done()?;
    b.model("shop.tag", "꼬리표")
        .field("name", text("이름").required())
        .field("partner_ids", one2many("거래처", "shop.partner", "tag_ids"))
        .field(
            "partner_count",
            integer("거래처 수")
                .compute(count_partners, &["partner_ids"])
                .stored(),
        )
        .permit("shop.clerk", "crud", Domain::All)
        .done()?;
    b.model("shop.partner", "거래처")
        .field("name", text("이름").required().tracked())
        .field("email", text("이메일"))
        .field("active", boolean("사용").default(true))
        .field("company_id", many2one("회사", "res.company"))
        .field(
            "parent_id",
            many2one("상위", "shop.partner").on_delete_restrict(),
        )
        .field("child_ids", one2many("하위", "shop.partner", "parent_id"))
        .field(
            "full_name",
            text("전체 이름")
                .compute(full_name, &["name", "parent_id.full_name"])
                .recursive()
                .stored(),
        )
        .field(
            "root_id",
            many2one("맨 위", "shop.partner")
                .compute(root, &["parent_id.root_id"])
                .recursive()
                .stored(),
        )
        .field("family_ids", one2many("한 식구", "shop.partner", "root_id"))
        .field(
            "family_size",
            integer("식구 수")
                .compute(family_size, &["family_ids"])
                .stored(),
        )
        .field("tag_ids", many2many("꼬리표", "shop.tag"))
        .field(
            "tag_text",
            text("꼬리표 이름").compute(tag_text, &["tag_ids.name"]),
        )
        .field(
            "limit",
            decimal("한도")
                .digits(2)
                .groups(&["shop.manager"])
                .tracked(),
        )
        .field(
            "order_ids",
            one2many("주문", "shop.order", "partner_id").readonly(),
        )
        .parent("parent_id")
        .title("name")
        .order("name")
        .search_by(&["name", "email"])
        .permit("shop.clerk", "crud", in_my_companies_or_shared())
        .done()?;
    b.model("shop.product", "상품")
        .field("name", text("이름").required())
        .field("price", money("가격", "currency_id"))
        .field("currency_id", many2one("통화", "shop.currency").required())
        .field("company_id", many2one("회사", "res.company"))
        .field("active", boolean("사용").default(true))
        .field(
            "kind",
            choice("종류", &[("goods", "물건"), ("service", "용역")]).default("goods"),
        )
        .order("name")
        .permit("shop.clerk", "r", in_my_companies_or_shared())
        .permit("shop.manager", "crud", in_my_companies_or_shared())
        .done()?;
    register_orders(b)?;
    b.model("shop.member", "회원")
        .field(
            "partner_id",
            many2one("거래처", "shop.partner")
                .delegate()
                .on_delete_cascade(),
        )
        .field("card", text("카드 번호"))
        .title("card")
        .unique(&["card"], "이미 있는 카드입니다.")
        .permit("shop.clerk", "crud", Domain::All)
        .done()
}

fn register_orders(b: &mut Builder) -> Res<()> {
    let states = [("draft", "초안"), ("open", "확정"), ("done", "완료")];
    b.model("shop.order", "주문")
        .field(
            "name",
            text("번호").readonly().no_copy().numbered("shop.order"),
        )
        .field(
            "partner_id",
            many2one("거래처", "shop.partner")
                .required()
                .check_company()
                .tracked(),
        )
        .field(
            "partner_email",
            related("이메일", "partner_id.email").editable(),
        )
        .field(
            "partner_name",
            related("거래처 이름", "partner_id.name").stored(),
        )
        .field("date", date("날짜").default(today()))
        .field(
            "state",
            choice("상태", &states)
                .readonly()
                .default("draft")
                .tracked(),
        )
        .field("user_id", many2one("담당자", "res.users").default(me()))
        .field(
            "company_id",
            many2one("회사", "res.company")
                .required()
                .default(my_company()),
        )
        .field(
            "currency_id",
            many2one("통화", "shop.currency")
                .required()
                .default_with(first_currency),
        )
        .field("line_ids", one2many("품목", "shop.line", "order_id").copy())
        .field("total", money("합계", "currency_id").stored().tracked())
        .field("quantity", decimal("수량").stored())
        .field(
            "line_count",
            integer("품목 수").compute(count_lines, &["line_ids"]),
        )
        .field(
            "is_big",
            boolean("큰 주문")
                .compute(is_big, &["line_count", "total"])
                .stored(),
        )
        .field("note", multiline("메모"))
        .compute(
            &["total", "quantity"],
            add_up,
            &["line_ids.subtotal", "line_ids.quantity"],
        )
        .order("date desc, id desc")
        .constraint(&["state", "line_ids"], check_lines)
        .action(Action::new("confirm", "확정", confirm).visible_when(field("state").eq("draft")))
        .action(
            Action::new("finish", "완료", finish)
                .visible_when(field("state").eq("open"))
                .groups(&["shop.manager"])
                .sudo(),
        )
        .permit("shop.clerk", "crud", in_my_companies())
        .restrict("d", field("state").eq("draft"))
        .done()?;
    b.model("shop.line", "주문 품목")
        .field(
            "order_id",
            many2one("주문", "shop.order")
                .required()
                .on_delete_cascade(),
        )
        .field("sequence", integer("순서").default(10))
        .field(
            "product_id",
            many2one("상품", "shop.product")
                .required()
                .check_company()
                .limit_to(field("active").eq(true)),
        )
        .field("company_id", related("회사", "order_id.company_id"))
        .field(
            "currency_id",
            related("통화", "order_id.currency_id").stored(),
        )
        .field("quantity", decimal("수량").digits(3).default(1))
        .field(
            "price",
            money("단가", "currency_id")
                .compute(product_price, &["product_id"])
                .reads(&["product_id.price"])
                .stored()
                .editable(),
        )
        .field(
            "subtotal",
            money("금액", "currency_id")
                .compute(subtotal, &["quantity", "price"])
                .stored(),
        )
        .order("sequence, id")
        .onchange(&["quantity"], warn_quantity)
        .permit("shop.clerk", "crud", field("order_id").allows(Access::Read))
        .done()
}

fn first_currency(tx: &mut Tx) -> Res<Value> {
    Ok(tx.find("shop.currency", Domain::All)?.into())
}

fn count_partners(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let count = tx.links("shop.tag", *id, "partner_ids")?.len();
        tx.assign("shop.tag", *id, "partner_count", count)?;
    }
    Ok(())
}

fn full_name(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let name = tx.text("shop.partner", *id, "name")?;
        let above = tx.text("shop.partner", *id, "parent_id.full_name")?;
        let full = if above.is_empty() {
            name
        } else {
            format!("{above} / {name}")
        };
        tx.assign("shop.partner", *id, "full_name", full)?;
    }
    Ok(())
}

fn root(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let above = tx.link("shop.partner", *id, "parent_id.root_id")?;
        tx.assign("shop.partner", *id, "root_id", above.unwrap_or(*id))?;
    }
    Ok(())
}

fn family_size(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let count = tx.links("shop.partner", *id, "family_ids")?.len();
        tx.assign("shop.partner", *id, "family_size", count)?;
    }
    Ok(())
}

fn tag_text(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut names = Vec::new();
        for tag in tx.links("shop.partner", *id, "tag_ids")? {
            names.push(tx.text("shop.tag", tag, "name")?);
        }
        tx.assign("shop.partner", *id, "tag_text", names.join(", "))?;
    }
    Ok(())
}

fn add_up(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let lines = tx.links("shop.order", *id, "line_ids")?;
        let total = tx.sum("shop.line", &lines, "subtotal")?;
        tx.assign("shop.order", *id, "total", total)?;
        let quantity = tx.sum("shop.line", &lines, "quantity")?;
        tx.assign("shop.order", *id, "quantity", quantity)?;
    }
    Ok(())
}

fn count_lines(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let count = tx.links("shop.order", *id, "line_ids")?.len();
        tx.assign("shop.order", *id, "line_count", count)?;
    }
    Ok(())
}

fn is_big(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let many = tx.int("shop.order", *id, "line_count")? >= 3;
        let dear = tx.dec("shop.order", *id, "total")? >= Dec::from(100_000);
        tx.assign("shop.order", *id, "is_big", many || dear)?;
    }
    Ok(())
}

fn product_price(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let price = tx.dec("shop.line", *id, "product_id.price")?;
        tx.assign("shop.line", *id, "price", price)?;
    }
    Ok(())
}

fn subtotal(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let quantity = tx.dec("shop.line", *id, "quantity")?;
        let price = tx.dec("shop.line", *id, "price")?;
        tx.assign("shop.line", *id, "subtotal", quantity.mul(price)?)?;
    }
    Ok(())
}

fn check_lines(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let state = tx.text("shop.order", *id, "state")?;
        if state != "draft" && tx.links("shop.order", *id, "line_ids")?.is_empty() {
            return Err(Error::Invalid(
                "품목이 없는 주문은 확정할 수 없습니다.".to_string(),
            ));
        }
    }
    Ok(())
}

fn confirm(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.write("shop.order", ids, vals! { "state" => "open" })?;
    Ok(Outcome::Done)
}

fn finish(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    tx.write(
        "shop.order",
        ids,
        vals! { "state" => "done", "note" => args.text("note") },
    )?;
    Ok(Outcome::Notice("끝났습니다.".to_string()))
}

fn warn_quantity(tx: &mut Tx, id: i64) -> Res<()> {
    if tx.dec("shop.line", id, "quantity")? > Dec::from(100) {
        tx.notice("수량이 많습니다.");
    }
    Ok(())
}

pub const NOW: i64 = 1_798_000_000;

pub fn clock() -> Clock {
    Clock::fixed(DateTime::from_secs(NOW).unwrap_or(DateTime::EPOCH))
}

/// What a test starts with.
pub struct Shop {
    pub db: Db,
    /// To be set when a test has made it unusable.
    pub is_lost: bool,
    pub won: i64,
    pub kim: i64,
    pub lee: i64,
    pub tea: i64,
    pub cup: i64,
}

pub fn open(b: Builder) -> Res<Shop> {
    fill(Db::for_tests(b.build()?, clock())?)
}

pub fn fill(mut db: Db) -> Res<Shop> {
    let ids = db.run(&Ctx::system(), |tx| {
        let won = tx.create("shop.currency", vals! { "name" => "KRW" })?;
        let kim = tx.create(
            "shop.partner",
            vals! { "name" => "김가네", "email" => "kim@example.com" },
        )?;
        let lee = tx.create("shop.partner", vals! { "name" => "이가네" })?;
        let product = |name: &str, price: i32| {
            vals! { "name" => name, "price" => price, "currency_id" => won }
        };
        let tea = tx.create("shop.product", product("녹차", 1500))?;
        let cup = tx.create("shop.product", product("찻잔", 12_000))?;
        Ok((won, kim, lee, tea, cup))
    })?;
    let (won, kim, lee, tea, cup) = ids;
    Ok(Shop {
        db,
        is_lost: false,
        won,
        kim,
        lee,
        tea,
        cup,
    })
}

/// Whatever a test did, PostgreSQL has the same as the memory.
impl Drop for Shop {
    fn drop(&mut self) {
        if !self.is_lost && !std::thread::panicking() {
            self.db.compare().unwrap();
        }
    }
}

impl Shop {
    pub fn new() -> Res<Shop> {
        open(builder()?)
    }

    /// Runs as the system.
    pub fn run<T, F: FnOnce(&mut Tx) -> Res<T>>(&mut self, work: F) -> Res<T> {
        self.db.run(&Ctx::system(), work)
    }

    pub fn dump(&mut self) -> Res<String> {
        self.run(|tx| tx.dump())
    }

    /// An order of `(product, quantity)`.
    pub fn order(&mut self, lines: &[(i64, i32)]) -> Res<i64> {
        let vals = order(self.kim, lines);
        self.run(|tx| tx.create("shop.order", vals))
    }

    pub fn user(&mut self, login: &str, groups: &[&str]) -> Res<i64> {
        self.run(|tx| {
            let codes: Vec<Value> = groups.iter().map(|code| Value::from(*code)).collect();
            let groups = tx.search("res.groups", field("code").is_in(codes))?;
            tx.create(
                "res.users",
                vals! { "name" => login, "login" => login, "group_ids" => groups },
            )
        })
    }
}

pub fn order(partner: i64, lines: &[(i64, i32)]) -> Vals {
    let mut commands = Vec::new();
    for (product, quantity) in lines {
        commands.push(line(*product, *quantity));
    }
    vals! { "partner_id" => partner, "line_ids" => commands }
}

pub fn line(product: i64, quantity: i32) -> Cmd {
    Cmd::Create(vals! { "product_id" => product, "quantity" => quantity })
}

pub fn dec(value: i32) -> Dec {
    Dec::from(value)
}

pub fn day(text: &str) -> Date {
    Date::parse(text).unwrap_or(Date::EPOCH)
}

/// The text of the error, which has to be of this kind.
pub fn refused<T>(result: Res<T>) -> String {
    match result {
        Ok(_) => "it worked".to_string(),
        Err(error) => match error {
            Error::Invalid(text) => format!("invalid: {text}"),
            Error::Access(text) => format!("access: {text}"),
            Error::NotFound(text) => format!("not found: {text}"),
            Error::Conflict(text) => format!("conflict: {text}"),
            Error::Storage(text) => format!("storage: {text}"),
            Error::Bug(text) => format!("bug: {text}"),
            Error::Overflow => "overflow".to_string(),
        },
    }
}
