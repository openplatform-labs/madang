//! A shop with orders in two currencies.

use mbase::{Dec, Res};
use mkernel::*;
use mui::testing::open;
use mui::*;

pub const MODULE: Module = Module {
    models,
    screens,
    admin: mui::no_screens,
};

fn models(b: &mut Builder) -> Res<()> {
    b.group("shop.clerk", "점원", &["base.user"]);
    b.model("res.currency", "통화")
        .field("name", text("코드").required())
        .field("symbol", text("기호"))
        .field("rounding", decimal("최소 단위").default(Dec::from(1)))
        .permit("base.user", "r", Domain::All)
        .done()?;
    b.model("shop.tag", "꼬리표")
        .field("name", text("이름").required())
        .permit("shop.clerk", "crud", Domain::All)
        .done()?;
    let states = [("draft", "초안"), ("open", "확정"), ("done", "완료")];
    b.model("shop.order", "주문")
        .field("name", text("번호").required())
        .field("customer", text("고객").required())
        .field("date", date("날짜").default(today()))
        .field("state", choice("상태", &states).default("draft"))
        .field("is_urgent", boolean("급함"))
        .field("cost", decimal("원가").digits(2).groups(&["base.system"]))
        .field("currency_id", many2one("통화", "res.currency").required())
        .field("total", money("합계", "currency_id"))
        .field("tag_ids", many2many("꼬리표", "shop.tag"))
        .field("line_ids", one2many("품목", "shop.line", "order_id"))
        .search_by(&["name", "customer"])
        .order("name")
        .action(Action::new("confirm", "확정", confirm).ask("확정할까요?"))
        .action(Action::new("set_password", "비밀번호", set_password))
        .permit("shop.clerk", "crud", Domain::All)
        .done()?;
    b.model("shop.line", "품목")
        .field(
            "order_id",
            many2one("주문", "shop.order")
                .required()
                .on_delete_cascade(),
        )
        .field("name", text("내용"))
        .permit("shop.clerk", "crud", Domain::All)
        .done()
}

fn confirm(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.write("shop.order", ids, vals! { "state" => "open" })?;
    Ok(Outcome::Done)
}

fn set_password(_: &mut Tx, _: &[i64], _: &Vals) -> Res<Outcome> {
    Ok(Outcome::Done)
}

fn screens(s: &mut Screens) {
    s.stage("shop", "가게", StageIcon::Sale);
    s.stage("empty", "빈 단계", StageIcon::Base);
    s.tones(
        "shop.order",
        "state",
        &[("open", Tone::Info), ("done", Tone::Good)],
    );
    s.button("shop.order", "confirm", Button::new().icon(Icon::Check));
    s.list(orders());
    s.form(FormView::new("shop.order"));
}

pub fn orders() -> ListView {
    ListView::new("shop.order", "주문")
        .stage("shop")
        .only(field("customer").ne("없음"))
        .columns(&["name", "customer", "state"])
        .column(Column::new("total").sum())
        .facet_each("state")
        .facet(Facet::new("urgent", "급함", field("is_urgent").eq(true)))
        .facet(Facet::computed("late", "지남", is_late).group("time"))
        .facet(Facet::new("today", "오늘", field("date").eq(today())).group("time"))
        .todo("state:draft")
}

fn is_late(tx: &mut Tx) -> Res<Domain> {
    Ok(field("date").lt(tx.today()))
}

/// Four orders for a clerk: 100, 200 and 300 won, and 5.50 dollars.
pub fn with_orders() -> Res<(App, i64)> {
    let app = open(&[MODULE])?;
    app.run(&Ctx::system(), |tx| {
        let won = vals! { "name" => "KRW", "symbol" => "₩" };
        let won = tx.create("res.currency", won)?;
        let cent = Dec::parse("0.01")?;
        let dollar = vals! { "name" => "USD", "symbol" => "$", "rounding" => cent };
        let dollar = tx.create("res.currency", dollar)?;
        let yesterday = tx.today().add_days(-1)?;
        for (name, customer, state, total, currency) in [
            ("A1", "김가네", "draft", "100", won),
            ("A2", "박가네", "open", "200", won),
            ("A3", "김가네", "draft", "5.5", dollar),
            ("A4", "없음", "draft", "300", won),
        ] {
            let order = vals! {
                "name" => name,
                "customer" => customer,
                "state" => state,
                "total" => Dec::parse(total)?,
                "currency_id" => currency,
                "is_urgent" => name == "A2",
            };
            let id = tx.create("shop.order", order)?;
            if name == "A1" {
                tx.write("shop.order", &[id], vals! { "date" => yesterday })?;
            }
        }
        Ok(())
    })?;
    let clerk = testing::user(&app, "clerk", &["shop.clerk"])?;
    Ok((app, clerk))
}
