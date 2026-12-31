//! What somebody has to do about a document: given beside it, done there or on "오늘".

use crate::hands::Hands;
use mbase::{Json, Res};
use mkernel::*;
use mui::testing::{Browser, open, user};
use mui::*;

const CASE: &str = "todos.case";
const HERE: &str = "form/todos.case/1";

/// A model that says nothing about activities, and keeps no history.
const CASES: Module = Module {
    models,
    screens,
    admin: |s: &mut Screens| {
        s.form(FormView::new(CASE).section(Section::new("main", "사건").fields(&["name"])));
    },
};

fn models(b: &mut Builder) -> Res<()> {
    b.group("todos.user", "담당", &["base.user"]);
    b.model(CASE, "사건")
        .field("name", text("제목").required())
        .field("owner_id", many2one("임자", "res.users"))
        .permit("base.system", "crud", Domain::All)
        .permit(
            "todos.user",
            "cru",
            field("owner_id").is_empty().or(field("owner_id").eq(me())),
        )
        .done()
}

fn screens(s: &mut Screens) {
    s.form(FormView::new(CASE).section(Section::new("main", "사건").fields(&["name"])));
}

struct Desk {
    app: App,
    kim: i64,
    lee: i64,
    stranger: i64,
}

fn desk() -> Res<Desk> {
    let app = open(&[CASES])?;
    let kim = user(&app, "kim", &["todos.user"])?;
    let lee = user(&app, "lee", &["todos.user"])?;
    let stranger = user(&app, "stranger", &["base.user"])?;
    app.run(&Ctx::system(), |tx| {
        tx.create(CASE, vals! { "name" => "합병 건" })
    })?;
    Ok(Desk {
        app,
        kim,
        lee,
        stranger,
    })
}

impl Desk {
    fn page(&self, user: i64, location: &str) -> Res<Browser<'_>> {
        let mut page = Browser::of(&self.app, user)?;
        page.visit(location)?;
        Ok(page)
    }

    /// As a person does it: the button, the questions, the answers.
    fn give(&self, to: i64, what: &str) -> Res<Browser<'_>> {
        let mut page = self.page(self.kim, HERE)?;
        page.press("main", "todos", "onNew", &[])?;
        page.put("dialog", "/answers/what", Json::from(what));
        let who = Json::obj(vec![
            ("id", Json::from(to.to_string().as_str())),
            ("label", Json::from("")),
        ]);
        page.put("dialog", "/answers/user", who);
        page.put("dialog", "/answers/due", Json::from("2027-01-05"));
        page.press("dialog", "run_give_todo", "action", &[])?;
        Ok(page)
    }
}

#[test]
fn it_is_given_on_a_document_and_done_on_today() -> Res<()> {
    let desk = desk()?;
    let page = desk.give(desk.lee, "서류 받기")?;
    assert!(!page.has("dialog"));
    assert_eq!(page.notice(), "'lee'에게 맡겼습니다.");
    assert_eq!(page.text("/todos/0/text"), "서류 받기");
    assert_eq!(page.text("/todos/0/who"), "lee · 맡긴 사람 kim");
    let mut today = desk.page(desk.lee, "home")?;
    assert_eq!(today.text("/queues/own_todos/items/0/title"), "서류 받기");
    assert_eq!(today.text("/queues/own_todos/items/0/location"), HERE);
    let sub = today.text("/queues/own_todos/items/0/sub");
    assert_eq!(sub, "사건 합병 건 · 맡긴 사람 kim");
    let id = today.text("/queues/own_todos/items/0/id");
    let done = [("id", id.as_str()), ("action", "done")];
    today.press("main", "queue", "onAction", &done)?;
    assert_eq!(today.notice(), "할 일을 끝냈습니다.");
    assert!(today.data("main", "/queues/own_todos").is_null());
    let mut page = desk.page(desk.kim, HERE)?;
    assert!(page.text("/todos/0/over").ends_with("lee 끝냄"));
    // Pressed on a page that was still open.
    page.press("main", "todos", "onClose", &done)?;
    assert_eq!(page.notice(), "이미 끝난 할 일입니다.");
    // Nobody else has it on "오늘".
    let other = desk.page(desk.kim, "home")?;
    assert!(other.data("main", "/queues/own_todos").is_null());
    Ok(())
}

#[test]
fn a_document_drops_it_without_touching_the_rest() -> Res<()> {
    let desk = desk()?;
    let mut page = desk.give(desk.kim, "내 일")?;
    assert_eq!(page.text("/todos/0/who"), "kim");
    let id = page.text("/todos/0/id");
    let sent = page.press(
        "main",
        "todos",
        "onClose",
        &[("id", &id), ("action", "dropped")],
    )?;
    let sent = Json::Arr(sent).to_string();
    assert!(!sent.contains("createSurface"), "{sent}");
    assert!(page.text("/todos/0/over").ends_with("kim 그만둠"));
    for (id, how) in [("x", "done"), ("999", "done"), (id.as_str(), "maybe")] {
        page.press("main", "todos", "onClose", &[("id", id), ("action", how)])?;
        assert!(!page.notice().is_empty(), "{id} {how}");
    }
    Ok(())
}

#[test]
fn who_cannot_read_the_document_gets_nothing() -> Res<()> {
    let desk = desk()?;
    let page = desk.give(desk.stranger, "서류 받기")?;
    assert!(page.has("dialog"));
    let told = page.data("dialog", "").to_string();
    assert!(told.contains("맡길 수 없습니다"), "{told}");
    desk.give(desk.lee, "서류 받기")?;
    // Now it belongs to somebody else.
    let kim = desk.kim;
    desk.app.run(&Ctx::system(), |tx| {
        tx.set(CASE, 1, "owner_id", Value::Ref(kim))
    })?;
    let mut page = desk.page(desk.lee, "home")?;
    let all = page.data("main", "").to_string();
    assert!(!all.contains("서류") && !all.contains("합병"), "{all}");
    let forged = |id: &str| {
        Json::obj(vec![
            ("here", Json::from("home")),
            ("id", Json::from(id)),
            ("action", Json::from("done")),
        ])
    };
    page.act("todo.close", forged("1"))?;
    let told = page.notice();
    page.act("todo.close", forged("999"))?;
    assert_eq!(told, page.notice());
    page.act("todo.new", Json::obj(vec![("here", Json::from(HERE))]))?;
    assert!(!page.has("dialog"));
    Ok(())
}

/// Colleagues are offered, but neither the program nor the account of a connection.
#[test]
fn only_people_are_offered() -> Res<()> {
    let desk = desk()?;
    desk.app.run(&Ctx::system(), |tx| {
        let company = tx.xid("base.company")?;
        tx.create(
            "ir.connection",
            vals! { "name" => "우체국", "company_id" => company },
        )
    })?;
    let mut page = desk.page(desk.kim, HERE)?;
    page.press("main", "todos", "onNew", &[])?;
    let input = page.component("dialog", "user").map(Json::to_string);
    let input = input.unwrap_or_default();
    let source = "dialog:mail.activity.new/user";
    assert!(input.contains(source), "{input}");
    let args = Json::obj(vec![
        ("source", Json::from(source)),
        ("query", Json::from("")),
        ("limit", Json::from(20i64)),
    ]);
    let found = page.call("recordSearch", args)?.to_string();
    assert!(
        found.contains("lee") && found.contains("stranger"),
        "{found}"
    );
    assert!(
        !found.contains("우체국") && !found.contains("시스템"),
        "{found}"
    );
    Ok(())
}
