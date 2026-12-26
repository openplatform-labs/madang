//! An office with orders, tasks and a secret book, for the home screen and the command line.

use mbase::{Dec, Error, Res};
use mkernel::*;
use mui::testing::{open, user};
use mui::*;

pub const OFFICE: Module = Module {
    models,
    screens,
    admin: screens,
};

fn models(b: &mut Builder) -> Res<()> {
    b.group("office.clerk", "직원", &["base.user"]);
    b.group("office.boss", "대표", &["office.clerk"]);
    b.model("res.currency", "통화")
        .field("name", text("코드").required())
        .field("symbol", text("기호"))
        .field("rounding", decimal("최소 단위").default(Dec::from(1)))
        .permit("base.user", "r", Domain::All)
        .done()?;
    b.model("office.customer", "거래처")
        .field("name", text("이름").required())
        .field("phone", text("전화"))
        .field("note", text("평가").groups(&["office.boss"]))
        .field("is_secret", boolean("비공개"))
        .search_by(&["name", "phone", "note"])
        .permit("office.clerk", "cru", field("is_secret").eq(false))
        .permit("office.boss", "crud", Domain::All)
        .done()?;
    let states = [("draft", "초안"), ("open", "확정"), ("done", "완료")];
    b.model("office.order", "주문")
        .field("name", text("번호").required())
        .field("customer_id", many2one("거래처", "office.customer"))
        .field("day", date("납기"))
        .field("state", choice("상태", &states).default("draft"))
        .field("currency_id", many2one("통화", "res.currency").required())
        .field("total", money("합계", "currency_id"))
        .search_by(&["name", "customer_id.name"])
        .order("name")
        .action(
            Action::new("confirm", "확정", confirm)
                .ask("주문을 확정할까요?")
                .visible_when(field("state").eq("draft")),
        )
        .action(Action::new("finish", "완료", finish).visible_when(field("state").eq("open")))
        .permit("office.clerk", "cru", Domain::All)
        .done()?;
    b.model("office.task", "업무")
        .field("name", text("할 일").required())
        .field("time", datetime("마감"))
        .field("trouble", text("문제"))
        .action(Action::new("done", "끝냄", make_trouble))
        .permit("office.clerk", "r", Domain::All)
        .permit("office.boss", "crud", Domain::All)
        .done()?;
    b.model("office.book", "비밀 장부")
        .field("name", text("이름").required())
        .permit("office.boss", "crud", Domain::All)
        .done()
}

fn confirm(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.write("office.order", ids, vals! { "state" => "open" })?;
    Ok(Outcome::Notice("주문을 확정했습니다.".to_string()))
}

fn finish(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.write("office.order", ids, vals! { "state" => "done" })?;
    Ok(Outcome::Done)
}

/// Writes first, so a test can see that nothing of it is kept.
fn make_trouble(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        let trouble = tx.text("office.task", *id, "trouble")?;
        tx.write("office.task", &[*id], vals! { "name" => "고침" })?;
        let text = "그럴 수 없습니다.".to_string();
        match trouble.as_str() {
            "" => {}
            "invalid" => return Err(Error::Invalid(text)),
            "access" => return Err(Error::Access(text)),
            "not found" => return Err(Error::NotFound(text)),
            "conflict" => return Err(Error::Conflict(text)),
            "overflow" => return Err(Error::Overflow),
            "storage" => return Err(Error::Storage("/secret/path".to_string())),
            _ => return Err(Error::Bug("office.rs:1".to_string())),
        }
    }
    Ok(Outcome::Done)
}

fn screens(s: &mut Screens) {
    // The rail has another order than the lists below.
    s.stage("work", "업무", StageIcon::Sale);
    s.stage("people", "사람", StageIcon::Lead);
    s.list(
        ListView::new("office.customer", "거래처")
            .stage("people")
            .columns(&["name"]),
    );
    s.list(
        ListView::new("office.order", "주문")
            .stage("work")
            .columns(&["name", "customer_id.name"])
            .facet_each("state")
            .sort("day")
            .todo("state:draft"),
    );
    s.list(
        ListView::new("office.order", "끝난 주문")
            .named("office.done")
            .stage("work")
            .only(field("state").eq("done"))
            .columns(&["name"]),
    );
    s.list(
        ListView::new("office.task", "할 일")
            .stage("work")
            .columns(&["name"]),
    );
    s.list(
        ListView::new("office.book", "비밀 장부")
            .stage("work")
            .columns(&["name"])
            .new_button("새 비밀"),
    );
    for model in [
        "office.customer",
        "office.order",
        "office.task",
        "office.book",
    ] {
        s.form(FormView::new(model).section(Section::new("main", "내용").fields(&["name"])));
    }
    s.report(
        ReportView::new("office.sales", "매출 보고", sales)
            .stage("work")
            .groups(&["office.boss"]),
    );
    s.command(
        Command::go("open", "진행 주문", "list/office.order?facets=state:open").detail("업무"),
    );
    s.command(Command::go("book", "장부 열기", "list/office.book"));
    s.queue(
        Queue::new("confirm", "확정할 주문", "office.order")
            .facets(&["state:draft"])
            .second("customer_id.name")
            .amount("total")
            .due("day")
            .action("confirm"),
    );
    s.queue(
        Queue::new("finish", "끝낼 주문", "office.order")
            .facets(&["state:open"])
            .action("finish")
            .empty("끝낼 주문이 없습니다."),
    );
    s.queue(
        Queue::new("tasks", "할 일", "office.task")
            .due("time")
            .action("done"),
    );
    s.queue(Queue::new("book", "장부", "office.book"));
    s.stat(Stat::sum("total", "주문 합계", "office.order", "total"));
    s.stat(Stat::count("count", "초안", "office.order").facets(&["state:draft"]));
    s.stat(Stat::computed("best", "목표", goal));
    s.stat(Stat::computed("broken", "고장", broken));
    s.stat(Stat::computed("none", "없음", nothing));
    s.stat(Stat::count("books", "장부", "office.book"));
    s.stat(Stat::computed("boss", "대표만", goal).groups(&["office.boss"]));
}

fn sales(_: &mut Tx, _: &Vals) -> Res<Report> {
    Ok(Report::new(Vec::new()))
}

/// Leads to a report that only the boss may see.
fn goal(tx: &mut Tx) -> Res<Option<StatValue>> {
    let won = tx.search("res.currency", Domain::All)?;
    let amounts = won.iter().map(|id| Amount {
        value: Dec::from(1000),
        currency: *id,
    });
    Ok(Some(StatValue {
        amounts: amounts.collect(),
        note: "지난달보다 많음".to_string(),
        tone: Tone::Good,
        trend: vec![Dec::from(1), Dec::from(2)],
        location: "report/office.sales".to_string(),
        ..StatValue::default()
    }))
}

fn broken(tx: &mut Tx) -> Res<Option<StatValue>> {
    // What a figure writes by mistake goes away with it.
    tx.sudo(|tx| tx.create("office.book", vals! { "name" => "실수" }))?;
    Err(Error::Bug("the figure is broken".to_string()))
}

fn nothing(_: &mut Tx) -> Res<Option<StatValue>> {
    Ok(None)
}

pub struct Office {
    pub app: App,
    pub clerk: i64,
    pub boss: i64,
}

/// Seven drafts for 누리상사, one open order for a secret customer in dollars, and a task.
pub fn office() -> Res<Office> {
    let app = open(&[OFFICE])?;
    app.run(&Ctx::system(), |tx| {
        let won = vals! { "name" => "KRW", "symbol" => "₩" };
        let won = tx.create("res.currency", won)?;
        let dollar = vals! { "name" => "USD", "symbol" => "$", "rounding" => Dec::parse("0.01")? };
        let dollar = tx.create("res.currency", dollar)?;
        let nuri = vals! { "name" => "누리상사", "phone" => "02-123", "note" => "비싸게" };
        let nuri = tx.create("office.customer", nuri)?;
        let secret = vals! { "name" => "그림자", "is_secret" => true };
        let secret = tx.create("office.customer", secret)?;
        let today = tx.today();
        for number in 1..=7 {
            let order = vals! {
                "name" => format!("S{number}"),
                "customer_id" => nuri,
                // The last one is the most urgent.
                "day" => today.add_days(6i32.wrapping_sub(number))?,
                "currency_id" => won,
                "total" => 1000,
            };
            tx.create("office.order", order)?;
        }
        let order = vals! {
            "name" => "X1",
            "customer_id" => secret,
            "state" => "open",
            "currency_id" => dollar,
            "total" => Dec::parse("5.5")?,
        };
        tx.create("office.order", order)?;
        let now = tx.now();
        tx.create("office.task", vals! { "name" => "전화", "time" => now })?;
        tx.create("office.book", vals! { "name" => "비밀 누리" })?;
        Ok(())
    })?;
    let clerk = user(&app, "clerk", &["office.clerk"])?;
    let boss = user(&app, "boss", &["office.boss"])?;
    Ok(Office { app, clerk, boss })
}

pub fn find(app: &App, model: &str, name: &str) -> Res<i64> {
    app.run(&Ctx::system(), |tx| {
        let found = tx.find(model, field("name").eq(name))?;
        found.ok_or_else(|| Error::Bug(format!("{name} is missing")))
    })
}

pub fn stored(app: &App, model: &str, id: i64, path: &str) -> Res<String> {
    app.run(&Ctx::system(), |tx| tx.text(model, id, path))
}
