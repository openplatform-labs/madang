//! The points 1 to 7 of `service/ACCEPTANCE.md`, written by those who judge and not by those who made the module.

use mbase::{Error, Json, Res};
use mkernel::{Ctx, Domain, Input, Received, Vals, field, vals};
use mpackage::declare::{self, Base};
use mprogram::standard;
use mui::App;
use mui::testing::{Browser, open_with, user};

const FILE: &str = include_str!("../../../packages/service.mod");
const MODEL: &str = "service.request";
const GROUP: &str = "service.user";
const ADDRESS: &str = "han@bluesail.example";

struct Desk {
    app: App,
    clerk: i64,
    company: i64,
    other: i64,
    partner: i64,
    product: i64,
    connection: i64,
    account: i64,
}

fn desk() -> Res<Desk> {
    let names = standard::names_of(standard::MODULES)?;
    let base = Base {
        modules: standard::MODULES,
        names: &names,
    };
    let (registry, channels) = declare::load(&base, &[FILE.to_string()])
        .map_err(|faults| Error::Bug(format!("{faults:?}")))?;
    let app = open_with(registry, channels, None)?;
    let clerk = user(&app, "clerk", &[GROUP])?;
    let made = app.run(&Ctx::system(), |tx| {
        let company = tx.xid("base.company")?;
        let currency = tx.get("res.company", company, "currency_id")?;
        let other = tx.create(
            "res.company",
            vals! { "name" => "여울별 상회", "currency_id" => currency },
        )?;
        let partner = tx.create(
            "res.partner",
            vals! { "name" => "푸른돛 가상상사", "email" => ADDRESS },
        )?;
        let product = tx.create(
            "product.product",
            vals! { "name" => "링바인더", "code" => "RING-1" },
        )?;
        let tasks = tx.search("ir.task", field("name").ne("draft/text"))?;
        let connection = tx.create(
            "ir.connection",
            vals! { "name" => "고객 창구", "company_id" => company, "task_ids" => tasks },
        )?;
        tx.new_token(connection)?;
        let account = tx
            .link("ir.connection", connection, "user_id")?
            .ok_or_else(|| Error::Bug("no account".to_string()))?;
        let groups = tx.search("res.groups", mkernel::field("code").eq(GROUP))?;
        tx.write("res.users", &[account], vals! { "group_ids" => groups })?;
        Ok((company, other, partner, product, connection, account))
    })?;
    let (company, other, partner, product, connection, account) = made;
    Ok(Desk {
        app,
        clerk,
        company,
        other,
        partner,
        product,
        connection,
        account,
    })
}

impl Desk {
    /// Brings a request with these parts beside what each has.
    fn bring(&self, key: &str, more: &str) -> Res<i64> {
        let parts = format!("{{\"sender\":\"{ADDRESS}\"{more}}}");
        let ctx = Ctx::user(self.account).company(self.company);
        let parts = Json::parse(&parts)?;
        let received = self.app.run(&ctx, |tx| {
            tx.receive(self.connection, "service.portal", key, &parts)
        })?;
        match received {
            Received::Done { model, id } if model == MODEL => Ok(id),
            other => Err(Error::Bug(format!("{other:?}"))),
        }
    }

    fn usual(&self, key: &str) -> Res<i64> {
        self.bring(key, SURE)
    }

    fn link(&self, id: i64, name: &str) -> Res<Option<i64>> {
        self.app
            .run(&Ctx::user(self.clerk), |tx| tx.link(MODEL, id, name))
    }

    fn state(&self, id: i64) -> Res<String> {
        self.app
            .run(&Ctx::user(self.clerk), |tx| tx.text(MODEL, id, "state"))
    }

    /// Presses a button as this user, without the screen.
    fn press(&self, who: i64, id: i64, button: &str) -> Res<()> {
        self.app.run(&Ctx::user(who), |tx| {
            tx.run_action(MODEL, button, &[id], &Vals::new())?;
            Ok(())
        })
    }

    /// Saves one field as whatever comes from outside does, without the form that would lock it.
    fn write(&self, id: i64, name: &str, value: impl Into<Input>) -> Res<()> {
        self.app.run(&Ctx::user(self.clerk), |tx| {
            let seen = tx.int(MODEL, id, "write_seq")?;
            let mut vals = Vals::new();
            vals.put(name, value);
            tx.save(MODEL, Some(id), seen, vals)?;
            Ok(())
        })
    }
}

const SURE: &str = r#","subject":"고리","body":"닫히지 않습니다.","is_verified":true,"is_urgent":false,"product_code":"RING-1","serial":"SN-1""#;

fn screen(page: &Browser) -> String {
    format!("{:?} {}", page.components("main"), page.data("main", ""))
}

#[test]
fn a_request_becomes_a_document_with_all_that_came() -> Res<()> {
    let desk = desk()?;
    let whole = r#","subject":"고리가 닫히지 않습니다","body":"어제부터","is_verified":false,"is_urgent":true,"product_code":"RING-1","serial":"SN-77","preferred_date":"2027-01-05""#;
    let id = desk.bring("one", whole)?;
    assert_eq!(desk.bring("one", whole)?, id);
    let bare = desk.bring("bare", r#","is_verified":true,"is_urgent":false"#)?;
    let mut page = Browser::of(&desk.app, desk.clerk)?;
    page.visit(&format!("form/{MODEL}/{id}"))?;
    let seen = screen(&page);
    for words in [
        ADDRESS,
        "고리가 닫히지 않습니다",
        "어제부터",
        "RING-1",
        "SN-77",
        "2027-01-05",
        "확인하지 않았습니다",
    ] {
        assert!(seen.contains(words), "{words}: {seen}");
    }
    page.visit(&format!("list/{MODEL}"))?;
    let label = desk
        .app
        .run(&Ctx::user(desk.clerk), |tx| tx.text(MODEL, bare, "name"))?;
    assert!(!label.trim().is_empty());
    assert!(screen(&page).contains(&label));
    desk.app.run(&Ctx::user(desk.clerk), |tx| {
        assert_eq!(tx.count(MODEL, Domain::All)?, 2);
        let letters = tx.messages(MODEL, id, 10)?;
        assert_eq!(letters.len(), 1);
        Ok(())
    })?;
    // Nothing goes out because something came in.
    let ctx = Ctx::user(desk.account).company(desk.company);
    let gone = desk
        .app
        .run(&ctx, |tx| tx.take_messages(desk.connection, 10))?;
    assert!(gone.is_empty());
    Ok(())
}

#[test]
fn only_what_is_known_for_sure_is_linked() -> Res<()> {
    let desk = desk()?;
    let id = desk.usual("sure")?;
    assert_eq!(desk.link(id, "partner_id")?, Some(desk.partner));
    assert_eq!(desk.link(id, "product_id")?, Some(desk.product));
    let unsure = desk.bring(
        "unsure",
        r#","is_verified":false,"is_urgent":false,"product_code":"RING-9""#,
    )?;
    assert_eq!(desk.link(unsure, "partner_id")?, None);
    assert_eq!(desk.link(unsure, "product_id")?, None);
    // People may choose.
    desk.write(unsure, "partner_id", desk.partner)?;
    desk.write(unsure, "product_id", desk.product)?;
    // One of the other company is none of ours; a second one of ours is one too many.
    for (company, expected) in [
        (desk.other, Some((desk.partner, desk.product))),
        (desk.company, None),
    ] {
        desk.app.run(&Ctx::system(), |tx| {
            tx.create(
                "res.partner",
                vals! { "name" => "하나 더", "email" => ADDRESS, "company_id" => company },
            )?;
            tx.create(
                "product.product",
                vals! { "name" => "하나 더", "code" => "RING-1", "company_id" => company },
            )?;
            Ok(())
        })?;
        let id = desk.usual(&format!("beside {company}"))?;
        assert_eq!(desk.link(id, "partner_id")?, expected.map(|it| it.0));
        assert_eq!(desk.link(id, "product_id")?, expected.map(|it| it.1));
    }
    // Many of the same are no reason to refuse a customer.
    desk.app.run(&Ctx::system(), |tx| {
        for _ in 0..40 {
            tx.create(
                "res.partner",
                vals! { "name" => "같은 주소", "email" => ADDRESS },
            )?;
        }
        Ok(())
    })?;
    let id = desk.usual("forty")?;
    assert_eq!(desk.link(id, "partner_id")?, None);
    Ok(())
}

#[test]
fn the_request_before_with_the_same_thing_is_linked() -> Res<()> {
    let desk = desk()?;
    let first = desk.usual("first")?;
    let second = desk.usual("second")?;
    let third = desk.usual("third")?;
    assert_eq!(desk.link(first, "before_id")?, None);
    assert_eq!(desk.link(second, "before_id")?, Some(first));
    assert_eq!(desk.link(third, "before_id")?, Some(second));
    let plain = r#","is_verified":true,"is_urgent":false,"product_code":"RING-1""#;
    desk.bring("no serial", plain)?;
    for (key, more) in [
        ("empty again", plain.to_string()),
        ("empty text", format!("{plain},\"serial\":\"\"")),
        ("other serial", format!("{plain},\"serial\":\"SN-2\"")),
        (
            "other code",
            r#","is_verified":true,"is_urgent":false,"product_code":"RING-2","serial":"SN-1""#
                .to_string(),
        ),
    ] {
        let id = desk.bring(key, &more)?;
        assert_eq!(desk.link(id, "before_id")?, None, "{key}");
    }
    // The same thing with the other company is not told here.
    desk.app.run(&Ctx::system(), |tx| {
        tx.create(MODEL, vals! { "company_id" => desk.other, "sender" => ADDRESS, "product_code" => "RING-7", "serial" => "SN-7", "comparable" => true })
    })?;
    let id = desk.bring(
        "theirs",
        r#","is_verified":true,"is_urgent":false,"product_code":"RING-7","serial":"SN-7""#,
    )?;
    assert_eq!(desk.link(id, "before_id")?, None);
    Ok(())
}

#[test]
fn the_work_goes_forward_only() -> Res<()> {
    let desk = desk()?;
    let id = desk.usual("work")?;
    assert!(desk.press(desk.clerk, id, "finish_request").is_err());
    desk.press(desk.clerk, id, "take_request")?;
    assert_eq!(desk.state(id)?, "working");
    assert_eq!(desk.link(id, "owner_id")?, Some(desk.clerk));
    assert!(desk.press(desk.clerk, id, "take_request").is_err());
    // Only blanks count as something written: a file has no words to tell them apart.
    assert!(desk.press(desk.clerk, id, "finish_request").is_err());
    desk.write(id, "work_done", "고리를 갈았습니다.")?;
    desk.press(desk.clerk, id, "finish_request")?;
    assert_eq!(desk.state(id)?, "done");
    let gone = desk.usual("gone")?;
    let mut page = Browser::of(&desk.app, desk.clerk)?;
    page.visit(&format!("form/{MODEL}/{gone}"))?;
    page.press("main", "run_cancel_request", "action", &[])?;
    page.press("dialog", "run_cancel_request_confirm", "action", &[])?;
    assert_eq!(desk.state(gone)?, "cancelled");
    for closed in [id, gone] {
        for button in ["take_request", "finish_request", "cancel_request"] {
            assert!(
                desk.press(desk.clerk, closed, button).is_err(),
                "{button} on {closed}"
            );
        }
        assert!(desk.write(closed, "work_done", "다시").is_err());
        assert!(desk.write(closed, "partner_id", desk.partner).is_err());
        assert!(desk.write(closed, "state", "new").is_err());
    }
    let open = desk.usual("open")?;
    for state in ["working", "done", "cancelled"] {
        assert!(desk.write(open, "state", state).is_err(), "{state}");
    }
    assert!(desk.write(open, "owner_id", desk.clerk).is_err());
    Ok(())
}

#[test]
fn only_the_group_sees_only_its_company() -> Res<()> {
    let desk = desk()?;
    let guest = user(&desk.app, "guest", &["base.user", "sales.all"])?;
    let id = desk.usual("ours")?;
    let theirs = desk.app.run(&Ctx::system(), |tx| {
        tx.create(
            MODEL,
            vals! { "company_id" => desk.other, "sender" => ADDRESS },
        )
    })?;
    desk.app.run(&Ctx::user(desk.clerk), |tx| {
        assert_eq!(tx.search(MODEL, Domain::All)?, vec![id]);
        assert!(tx.messages(MODEL, theirs, 10).is_err());
        assert!(tx.set(MODEL, theirs, "work_done", "몰래").is_err());
        assert!(tx.set(MODEL, id, "company_id", desk.other).is_err());
        Ok(())
    })?;
    let mut page = Browser::of(&desk.app, guest)?;
    assert!(!page.data("shell", "/rail").to_string().contains(MODEL));
    for place in [format!("list/{MODEL}"), format!("form/{MODEL}/{id}")] {
        let _ = page.visit(&place);
        assert!(!screen(&page).contains(ADDRESS), "{place}");
        assert!(!screen(&page).contains("고리"), "{place}");
    }
    assert!(desk.press(guest, id, "take_request").is_err());
    Ok(())
}

#[test]
fn an_answer_can_be_written_once_somebody_works_on_it() -> Res<()> {
    let desk = desk()?;
    let id = desk.usual("answer")?;
    let stranger = desk.bring("stranger", r#","is_verified":false,"is_urgent":false"#)?;
    desk.press(desk.clerk, stranger, "take_request")?;
    let mut page = Browser::of(&desk.app, desk.clerk)?;
    let button = "run_send_to_partner_id";
    for closed in [id, stranger] {
        page.visit(&format!("form/{MODEL}/{closed}"))?;
        assert!(page.press("main", button, "action", &[]).is_err());
    }
    desk.press(desk.clerk, id, "take_request")?;
    page.visit(&format!("list/{MODEL}"))?;
    page.visit(&format!("form/{MODEL}/{id}"))?;
    page.press("main", button, "action", &[])?;
    assert!(page.data("dialog", "").to_string().contains(ADDRESS));
    Ok(())
}

#[test]
fn a_day_passes_without_anybody_touching_the_document() -> Res<()> {
    let desk = desk()?;
    // The clock of these tests stands at 2026-12-24.
    let day = |text: &str| {
        format!(",\"is_verified\":true,\"is_urgent\":false,\"preferred_date\":\"{text}\"")
    };
    let late = desk.bring("late", &day("2026-12-23"))?;
    let today = desk.bring("today", &day("2026-12-24"))?;
    let closed = desk.bring("closed", &day("2026-12-20"))?;
    let none = desk.bring("none", r#","is_verified":true,"is_urgent":false"#)?;
    desk.press(desk.clerk, closed, "take_request")?;
    desk.write(closed, "work_done", "했습니다.")?;
    desk.press(desk.clerk, closed, "finish_request")?;
    let mut page = Browser::of(&desk.app, desk.clerk)?;
    page.visit(&format!("list/{MODEL}?facets=overdue"))?;
    let seen = screen(&page);
    let name = |id: i64| {
        desk.app
            .run(&Ctx::user(desk.clerk), |tx| tx.text(MODEL, id, "name"))
    };
    assert!(seen.contains(&name(late)?), "{seen}");
    for other in [today, closed, none] {
        assert!(!seen.contains(&name(other)?), "{seen}");
    }
    Ok(())
}
