//! A draft is asked for beside a document, comes back as a text, and shows only to whoever asked.

use crate::hands::Hands;
use mbase::{Json, Res};
use mkernel::*;
use mui::testing::{Browser, open, user};
use mui::*;

const CASE: &str = "drafts.case";
const HERE: &str = "form/drafts.case/1";

const CASES: Module = Module {
    models: |b| {
        b.group("drafts.user", "담당", &["base.user"]);
        b.model(CASE, "사건")
            .field("name", text("제목").required())
            .field("note", multiline("비고"))
            .logged()
            .permit("drafts.user", "crud", Domain::All)
            .done()
    },
    screens: |s| {
        s.form(FormView::new(CASE).section(Section::new("main", "사건").fields(&["name"])));
    },
    admin: |s| {
        s.form(FormView::new(CASE).section(Section::new("main", "사건").fields(&["name"])));
    },
};

struct Desk {
    app: App,
    kim: i64,
    lee: i64,
    connection: i64,
}

fn desk() -> Res<Desk> {
    let app = open(&[CASES])?;
    let kim = user(&app, "kim", &["drafts.user"])?;
    let lee = user(&app, "lee", &["drafts.user"])?;
    let connection = app.run(&Ctx::system(), |tx| {
        tx.create(CASE, vals! { "name" => "합병 건", "note" => "급함" })?;
        let tasks = tx.search("ir.task", field("name").eq("draft/text"))?;
        let company = tx.xid("base.company")?;
        let vals = vals! { "name" => "기계", "company_id" => company, "task_ids" => tasks };
        let connection = tx.create("ir.connection", vals)?;
        tx.new_token(connection)?;
        Ok(connection)
    })?;
    Ok(Desk {
        app,
        kim,
        lee,
        connection,
    })
}

impl Desk {
    fn page(&self, who: i64) -> Res<Browser<'_>> {
        let mut page = Browser::of(&self.app, who)?;
        page.visit(HERE)?;
        Ok(page)
    }

    fn allow(&self) -> Res<i64> {
        self.app.run(&Ctx::system(), |tx| {
            let vals = vals! { "model" => CASE, "what" => "field", "field" => "note" };
            tx.create("ir.outgoing", vals)
        })
    }

    fn write(&self, text: &str) -> Res<bool> {
        let connection = self.connection;
        let account = self.app.run(&Ctx::system(), |tx| {
            tx.link("ir.connection", connection, "user_id")
        })?;
        self.app.run(&Ctx::user(account.unwrap_or(0)), |tx| {
            let Some(order) = tx.take_draft(connection)? else {
                return Ok(false);
            };
            let which = (order.no, order.mark.as_str(), order.attempt);
            tx.end_draft(connection, which, &Written::Done(text.to_string()))
        })
    }
}

fn act(page: &mut Browser, name: &str, key: &str, value: &str) -> Res<()> {
    let args = vec![("here", Json::from(HERE)), (key, Json::from(value))];
    page.act(name, Json::obj(args)).map(|_| ())
}

#[test]
fn a_draft_comes_to_whoever_asked() -> Res<()> {
    let desk = desk()?;
    let mut page = desk.page(desk.kim)?;
    assert_eq!(page.data("main", "/drafts"), Json::Null);
    act(&mut page, "draft.ask", "text", "줄여 줘")?;
    assert!(
        page.notice().contains("부탁할 수 없습니다"),
        "{}",
        page.notice()
    );
    desk.allow()?;
    let mut page = desk.page(desk.kim)?;
    assert!(
        format!("{:?}", page.components("main")).contains("비고"),
        "what leaves"
    );
    act(&mut page, "draft.ask", "text", "  줄여 줘 ")?;
    assert_eq!(page.text("/drafts/0/ask"), "줄여 줘");
    assert_eq!(page.text("/drafts/0/state/text"), "기다리는 중");
    assert!(desk.write("한 줄\n<b>둘째</b> 줄")?);
    page.visit("home")?;
    let news = page.data("main", "/queues/own_news").to_string();
    assert!(news.contains("부탁한 초안이 왔음"), "{news}");
    page.visit(HERE)?;
    assert_eq!(page.text("/drafts/0/text"), "한 줄\n<b>둘째</b> 줄");
    assert_eq!(page.text("/drafts/0/basis"), "비고");
    let other = desk.page(desk.lee)?;
    assert_eq!(other.data("main", "/drafts"), Json::Arr(Vec::new()));
    let id = page.text("/drafts/0/id");
    let mut other = other;
    let _ = act(&mut other, "draft.drop", "id", &id);
    page.visit(HERE)?;
    assert_eq!(page.text("/drafts/0/id"), id, "nobody else drops it");
    act(&mut page, "draft.drop", "id", &id)?;
    assert_eq!(page.data("main", "/drafts"), Json::Arr(Vec::new()));
    Ok(())
}
