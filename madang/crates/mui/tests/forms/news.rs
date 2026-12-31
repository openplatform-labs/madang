//! Who follows a document hears of it on "오늘", as long as they may read it.

use crate::hands::Hands;
use mbase::{Json, Res};
use mkernel::*;
use mui::testing::{Browser, open, user};
use mui::*;

const CASE: &str = "news.case";
const HERE: &str = "form/news.case/1";

/// A model that says nothing about followers. It only keeps a history.
const CASES: Module = Module {
    models,
    screens,
    admin: |s: &mut Screens| {
        s.form(FormView::new(CASE).section(Section::new("main", "사건").fields(&["name"])));
    },
};

fn models(b: &mut Builder) -> Res<()> {
    b.group("news.user", "담당", &["base.user"]);
    b.model("news.plain", "쪽지")
        .field("name", text("제목").required())
        .permit("news.user", "crud", Domain::All)
        .done()?;
    b.model(CASE, "사건")
        .field("name", text("제목").required().tracked())
        .field("owner_id", many2one("임자", "res.users"))
        .logged()
        .permit("base.system", "crud", Domain::All)
        .permit(
            "news.user",
            "cru",
            field("owner_id").is_empty().or(field("owner_id").eq(me())),
        )
        .done()
}

fn screens(s: &mut Screens) {
    s.form(FormView::new(CASE).section(Section::new("main", "사건").fields(&["name"])));
    s.form(FormView::new("news.plain").section(Section::new("main", "쪽지").fields(&["name"])));
}

struct Desk {
    app: App,
    kim: i64,
    lee: i64,
}

fn desk() -> Res<Desk> {
    let app = open(&[CASES])?;
    let kim = user(&app, "kim", &["news.user"])?;
    let lee = user(&app, "lee", &["news.user"])?;
    app.run(&Ctx::system(), |tx| {
        tx.create("news.plain", vals! { "name" => "쪽지" })?;
        tx.create(CASE, vals! { "name" => "합병 건" })
    })?;
    Ok(Desk { app, kim, lee })
}

impl Desk {
    fn page(&self, user: i64, location: &str) -> Res<Browser<'_>> {
        let mut page = Browser::of(&self.app, user)?;
        page.visit(location)?;
        Ok(page)
    }

    fn post(&self, text: &str) -> Res<i64> {
        self.app
            .run(&Ctx::user(self.kim), |tx| tx.post(CASE, 1, text))
    }

    fn follow(&self) -> Res<Browser<'_>> {
        let mut page = self.page(self.lee, HERE)?;
        toggle(&mut page, true)?;
        Ok(page)
    }
}

fn toggle(page: &mut Browser, on: bool) -> Res<()> {
    let args = vec![("here", Json::from(HERE)), ("on", Json::from(on))];
    page.act("follow.set", Json::obj(args)).map(|_| ())
}

/// On the way to "오늘" on the left.
fn waiting(page: &Browser) -> Json {
    page.data("shell", "/rail/0/count")
}

#[test]
fn who_follows_a_document_hears_of_it() -> Res<()> {
    let desk = desk()?;
    let mut page = desk.follow()?;
    assert_eq!(page.data("main", "/follow/on"), Json::from(true));
    assert_eq!(page.text("/follow/names"), "lee");
    desk.post("고객과\n통화함")?;
    desk.app.run(&Ctx::user(desk.kim), |tx| {
        tx.set(CASE, 1, "name", "분할 건")
    })?;
    page.visit("home")?;
    assert_eq!(waiting(&page), Json::from(1i64));
    let item = |name: &str| format!("/queues/own_news/items/0/{name}");
    assert_eq!(page.text(&item("title")), "사건 분할 건");
    assert_eq!(page.text(&item("location")), HERE);
    assert_eq!(
        page.text(&item("sub")),
        "kim: 제목 합병 건 → 분할 건 외 1건"
    );
    let id = page.text(&item("id"));
    page.press(
        "main",
        "queue",
        "onAction",
        &[("id", &id), ("action", "seen")],
    )?;
    assert!(page.data("main", "/queues/own_news").is_null());
    assert_ne!(waiting(&page), Json::from(1i64));
    // To open the document is enough, too.
    desk.post("고객과\n통화함")?;
    page.visit("home")?;
    assert_eq!(page.text(&item("sub")), "kim: 메모 \"고객과 통화함\"");
    page.visit(HERE)?;
    page.visit("home")?;
    assert!(page.data("main", "/queues/own_news").is_null());
    page.visit(HERE)?;
    toggle(&mut page, false)?;
    assert_eq!(page.text("/follow/names"), "");
    desk.post("고객과 통화함")?;
    page.visit("home")?;
    assert!(page.data("main", "/queues/own_news").is_null());
    Ok(())
}

#[test]
fn nothing_is_left_with_who_loses_the_document() -> Res<()> {
    let desk = desk()?;
    let mut page = desk.follow()?;
    desk.post("특별 할인")?;
    page.visit("home")?;
    let id = page.text("/queues/own_news/items/0/id");
    let kim = desk.kim;
    desk.app.run(&Ctx::system(), |tx| {
        tx.set(CASE, 1, "owner_id", Value::Ref(kim))
    })?;
    desk.post("특별 할인 둘")?;
    page.visit("home")?;
    let all = page.data("main", "").to_string();
    assert!(!all.contains("특별") && !all.contains("합병"), "{all}");
    assert_ne!(waiting(&page), Json::from(1i64));
    let see = |page: &mut Browser, id: &str| -> Res<String> {
        let args = vec![
            ("here", Json::from("home")),
            ("id", Json::from(id)),
            ("action", Json::from("seen")),
        ];
        page.act("news.seen", Json::obj(args))?;
        Ok(page.notice())
    };
    let told = see(&mut page, &id)?;
    assert!(!told.is_empty());
    assert_eq!(told, see(&mut page, "999")?);
    toggle(&mut page, true)?;
    assert!(page.data("main", "/follow").is_null());
    // Nor is the name of who can't hear any more on the document.
    let other = desk.page(kim, HERE)?;
    assert_eq!(other.text("/follow/names"), "");
    Ok(())
}

#[test]
fn it_stands_only_where_something_can_be_told() -> Res<()> {
    let desk = desk()?;
    let page = desk.page(desk.kim, HERE)?;
    assert!(page.component("main", "followers").is_some());
    let page = desk.page(desk.kim, "form/news.plain/1")?;
    assert!(page.component("main", "todos").is_some());
    assert!(page.component("main", "followers").is_none());
    Ok(())
}
