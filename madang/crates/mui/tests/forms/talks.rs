//! What was said with people outside, in the column of the history: who sees it, and who decides about a letter that may
//! have gone.

use crate::hands::Hands;
use mbase::{Error, Json, Res};
use mkernel::*;
use mui::testing::{Browser, open, user};
use mui::*;

const CASE: &str = "talks.case";
const HERE: &str = "form/talks.case/1";

const TALKS: Module = Module {
    models,
    screens,
    admin: mui::no_screens,
};

fn models(b: &mut Builder) -> Res<()> {
    b.group("talks.reader", "읽는 사람", &["base.user"]);
    b.group("talks.writer", "쓰는 사람", &["talks.reader"]);
    b.group("talks.guest", "이력이 없는 사람", &["base.user"]);
    b.model(CASE, "사건")
        .field("name", text("제목").required())
        .field("company_id", many2one("회사", "res.company").required())
        .logged()
        .history_for(&["talks.guest", "talks.writer"])
        .talks_for(&["talks.reader"], &["talks.writer"])
        .permit("base.user", "cru", Domain::All)
        .done()
}

fn screens(s: &mut Screens) {
    s.form(FormView::new(CASE).section(Section::new("main", "사건").fields(&["name"])));
}

struct Desk {
    app: App,
    writer: i64,
    connection: i64,
    company: i64,
}

fn desk() -> Res<Desk> {
    let app = open(&[TALKS])?;
    let writer = user(&app, "writer", &["talks.writer"])?;
    let (company, connection) = app.run(&Ctx::system(), |tx| {
        let company = tx.xid("base.company")?;
        tx.create(
            CASE,
            vals! { "name" => "깨진 유리잔", "company_id" => company },
        )?;
        let tasks = tx.search("ir.task", field("name").ne("draft/text"))?;
        let vals = vals! { "name" => "우체국", "company_id" => company, "task_ids" => tasks };
        let connection = tx.create("ir.connection", vals)?;
        tx.new_token(connection)?;
        tx.post(CASE, 1, "안에서만 볼 메모")?;
        tx.add_message(CASE, 1, &letter(Way::In, "유리잔이 깨졌습니다."))?;
        Ok((company, connection))
    })?;
    let desk = Desk {
        app,
        writer,
        connection,
        company,
    };
    desk.send("새로 보내 드리겠습니다.")?;
    Ok(desk)
}

fn letter(way: Way, body: &str) -> Letter {
    Letter {
        way,
        other: "kim@example.com".to_string(),
        subject: "유리잔".to_string(),
        body: body.to_string(),
    }
}

impl Desk {
    fn send(&self, body: &str) -> Res<i64> {
        let writer = Ctx::user(self.writer).company(self.company);
        self.app.run(&writer, |tx| {
            tx.add_message(CASE, 1, &letter(Way::Out, body))
        })
    }

    /// The connector takes everything, and can't tell what became of it.
    fn lose(&self) -> Res<usize> {
        let connection = self.connection;
        let account = self.app.run(&Ctx::system(), |tx| {
            tx.link("ir.connection", connection, "user_id")
        })?;
        let account = account.ok_or_else(|| Error::Bug("no account".to_string()))?;
        let ctx = Ctx::user(account).company(self.company);
        self.app.run(&ctx, |tx| {
            let parcels = tx.take_messages(connection, 10)?;
            for parcel in &parcels {
                let which = (parcel.no, parcel.mark.as_str(), parcel.attempt);
                tx.end_parcel(connection, which, End::Unsure, "선이 끊겼습니다.")?;
            }
            Ok(parcels.len())
        })
    }

    fn page(&self, user: i64) -> Res<Browser<'_>> {
        let mut page = Browser::of(&self.app, user)?;
        page.visit(HERE)?;
        Ok(page)
    }
}

/// The kinds of the entries, the latest first.
fn kinds(page: &Browser<'_>) -> Vec<String> {
    let log = page.data("main", "/log");
    let all = log.as_arr().unwrap_or_default();
    all.iter()
        .map(|entry| entry.str("kind").unwrap_or_default().to_string())
        .collect()
}

#[test]
fn what_was_said_stands_among_the_history() -> Res<()> {
    let desk = desk()?;
    let page = desk.page(desk.writer)?;
    assert_eq!(kinds(&page), ["sent", "received", "system", "note"]);
    assert_eq!(page.text("/log/0/author"), "writer");
    assert_eq!(page.text("/log/0/other"), "kim@example.com");
    assert_eq!(page.text("/log/0/text"), "새로 보내 드리겠습니다.");
    assert_eq!(page.text("/log/0/state/text"), "보낼 차례를 기다림");
    assert_eq!(page.text("/log/1/subject"), "유리잔");
    assert!(page.data("main", "/log/1/state").is_null());
    // Nothing to decide.
    assert!(!page.data("main", "/log").to_string().contains("undecided"));
    Ok(())
}

#[test]
fn everybody_sees_only_their_part() -> Res<()> {
    let desk = desk()?;
    desk.lose()?;
    let reader = user(&desk.app, "reader", &["talks.reader"])?;
    let mut page = desk.page(reader)?;
    // The note is not for this one, and there is nothing to write a note into.
    assert_eq!(kinds(&page), ["sent", "received"]);
    let shown = page.component("main", "timeline").unwrap().to_string();
    assert!(
        !shown.contains("onPost") && !shown.contains("onSettle"),
        "{shown}"
    );
    assert!(!page.data("main", "/log").to_string().contains("undecided"));
    let id = page.text("/log/0/id");
    let context = |how: &str| {
        Json::obj(vec![
            ("here", Json::from(HERE)),
            ("id", Json::from(id.as_str())),
            ("how", Json::from(how)),
        ])
    };
    page.act("message.settle", context("again"))?;
    assert!(
        page.notice().contains("권한이 없습니다"),
        "{}",
        page.notice()
    );

    let guest = user(&desk.app, "guest", &["talks.guest"])?;
    let page = desk.page(guest)?;
    assert_eq!(kinds(&page), ["system", "note"]);
    assert!(!page.data("main", "").to_string().contains("유리잔이 깨졌"));
    let nobody = user(&desk.app, "nobody", &["base.user"])?;
    let mut page = desk.page(nobody)?;
    assert!(page.component("main", "timeline").is_none());
    page.act("message.settle", context("sent"))?;
    assert!(
        page.notice().contains("권한이 없습니다"),
        "{}",
        page.notice()
    );
    assert_eq!(desk.lose()?, 0);
    Ok(())
}

#[test]
fn a_person_decides_about_what_may_have_gone() -> Res<()> {
    let desk = desk()?;
    assert_eq!(desk.lose()?, 1);
    let mut page = desk.page(desk.writer)?;
    assert_eq!(page.text("/log/0/state/text"), "갔는지 모름");
    assert_eq!(page.text("/log/0/reason"), "선이 끊겼습니다.");
    let id = page.text("/log/0/id");
    let press = |page: &mut Browser<'_>, how: &str| {
        page.press("main", "timeline", "onSettle", &[("id", &id), ("how", how)])
    };
    press(&mut page, "again")?;
    assert_eq!(page.text("/log/0/state/text"), "보낼 차례를 기다림");
    // Pressed on another page that is still open.
    press(&mut page, "again")?;
    assert!(
        page.notice().contains("정할 것이 없는"),
        "{}",
        page.notice()
    );
    assert_eq!(desk.lose()?, 1);
    let mut page = desk.page(desk.writer)?;
    press(&mut page, "sent")?;
    assert_eq!(page.text("/log/0/state/text"), "보냄");
    assert_eq!(desk.lose()?, 0);
    for (id, how) in [
        ("m999", "sent"),
        ("1", "sent"),
        ("", "sent"),
        (id.as_str(), "maybe"),
    ] {
        page.press("main", "timeline", "onSettle", &[("id", id), ("how", how)])?;
        assert!(!page.notice().is_empty(), "{id} {how}");
    }
    Ok(())
}

#[test]
fn a_long_letter_is_cut_on_the_screen_only() -> Res<()> {
    let desk = desk()?;
    desk.send(&"가".repeat(20_000))?;
    let page = desk.page(desk.writer)?;
    let shown = page.text("/log/0/text");
    assert!(shown.chars().count() < 4_100 && shown.contains("앞부분만"));
    let clerk = Ctx::user(desk.writer).company(desk.company);
    let kept = desk.app.run(&clerk, |tx| tx.messages(CASE, 1, 1))?;
    assert_eq!(kept[0].letter.body.chars().count(), 20_000);
    Ok(())
}

#[test]
fn what_is_to_be_decided_is_not_pushed_out() -> Res<()> {
    let desk = desk()?;
    desk.lose()?;
    for number in 0..60 {
        desk.send(&format!("편지 {number}"))?;
    }
    let mut page = desk.page(desk.writer)?;
    let sent = |page: &Browser<'_>| kinds(page).iter().filter(|kind| *kind == "sent").count();
    assert_eq!(sent(&page), 51);
    assert_eq!(page.text("/log/50/text"), "새로 보내 드리겠습니다.");
    let id = page.text("/log/50/id");
    page.press(
        "main",
        "timeline",
        "onSettle",
        &[("id", &id), ("how", "sent")],
    )?;
    assert_eq!(sent(&page), 50);
    Ok(())
}

/// An answer whose sender nobody vouches for.
#[test]
fn a_person_decides_about_a_doubtful_answer() -> Res<()> {
    let desk = desk()?;
    let connection = desk.connection;
    let account = desk.app.run(&Ctx::system(), |tx| {
        tx.link("ir.connection", connection, "user_id")
    })?;
    let ctx = Ctx::user(account.unwrap()).company(desk.company);
    let reply = desk.app.run(&ctx, |tx| {
        Ok(tx.take_messages(connection, 1)?[0].reply.clone())
    })?;
    for key in ["1", "2"] {
        let parts = Json::obj(vec![
            ("reply", Json::from(reply.as_str())),
            ("sender", Json::from("kim@example.com")),
            ("body", Json::from(format!("계좌가 바뀌었습니다. {key}"))),
            ("is_verified", Json::from(false)),
            ("is_automatic", Json::from(false)),
        ]);
        desk.app
            .run(&ctx, |tx| tx.receive(connection, "mail.reply", key, &parts))?;
    }
    let reader = user(&desk.app, "reader", &["talks.reader"])?;
    assert_eq!(kinds(&desk.page(reader)?), ["sent", "received"]);
    let mut page = Browser::of(&desk.app, desk.writer)?;
    page.visit("home")?;
    assert!(
        page.data("main", "").to_string().contains("확인할 답장"),
        "whoever has written is told"
    );
    page.visit(HERE)?;
    assert_eq!(page.text("/log/0/state/text"), "확인할 답장");
    assert_eq!(page.data("main", "/log/0/held"), Json::from(true));
    assert!(page.text("/log/0/reason").contains("확인하지 못했습니다"));
    let decide = |page: &mut Browser<'_>, how: &str| {
        let id = page.text("/log/0/id");
        page.press("main", "timeline", "onSettle", &[("id", &id), ("how", how)])
    };
    decide(&mut page, "drop")?;
    assert_eq!(page.text("/log/0/text"), "계좌가 바뀌었습니다. 1");
    decide(&mut page, "keep")?;
    assert!(page.data("main", "/log/0/held").is_null());
    assert!(page.text("/log/0/reason").contains("writer 님이 대화에"));
    decide(&mut page, "drop")?;
    assert!(
        page.notice().contains("정할 것이 없는"),
        "{}",
        page.notice()
    );
    assert_eq!(kinds(&desk.page(reader)?), ["received", "sent", "received"]);
    Ok(())
}
