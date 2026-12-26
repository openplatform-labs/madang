//! A saved record on the screen.

use crate::deal::{MODULE, Office};
use crate::hands::{Hands, record};
use mbase::{Json, Res};
use mkernel::*;
use mui::place::Place;
use mui::testing::Browser;
use mui::{FormView, Lines, Module, Screens, Step, Tone};

fn seen_by(office: &Office, user: i64) -> Res<Browser<'_>> {
    let mut browser = Browser::of(&office.app, user)?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    Ok(browser)
}

fn children(browser: &Browser, id: &str) -> Vec<String> {
    let component = browser.component("main", id).unwrap();
    let ids = component.get("children").unwrap().as_arr().unwrap().iter();
    ids.map(|id| id.as_str().unwrap().to_string()).collect()
}

/// Some tags are secret, also for those who see the order that has them.
const SECRET_TAGS: Module = Module {
    models: |b: &mut Builder| {
        b.extend("deal.tag")
            .field("is_secret", boolean("비공개"))
            .restrict("r", field("is_secret").eq(false))
            .done()
    },
    screens: |_: &mut Screens| {},
    admin: mui::no_screens,
};

#[test]
fn hidden_tags_are_neither_named_nor_lost() -> Res<()> {
    let office = Office::with(&[MODULE, SECRET_TAGS])?;
    let [open, secret, new] = office.meanwhile(|tx| {
        let open = tx.create("deal.tag", vals! { "name" => "단골" })?;
        let secret = vals! { "name" => "체납자", "is_secret" => true };
        let secret = tx.create("deal.tag", secret)?;
        let new = tx.create("deal.tag", vals! { "name" => "급행" })?;
        tx.set("deal.order", office.order, "tag_ids", vec![open, secret])?;
        Ok([open, secret, new])
    })?;
    let mut browser = seen_by(&office, office.clerk)?;
    assert_eq!(browser.text("/records/tag_ids/0/label"), "단골");
    browser.press("main", "edit", "action", &[])?;
    let tags = Json::Arr(vec![record(new, "급행")]);
    browser.fill("tag_ids", tags)?;
    browser.press("main", "save", "action", &[])?;
    assert!(browser.component("main", "edit").is_some());
    assert!(!browser.session().contains("체납자"));
    let kept = office.meanwhile(|tx| tx.links("deal.order", office.order, "tag_ids"))?;
    assert_eq!(kept, [secret, new]);
    assert!(!kept.contains(&open));
    Ok(())
}

#[test]
fn a_record_with_everything_around_it() -> Res<()> {
    let office = Office::new()?;
    let browser = seen_by(&office, office.clerk)?;
    assert_eq!(
        (browser.text("/title"), browser.text("/kind")),
        ("D1".into(), "주문".into())
    );
    assert_eq!(browser.text("/amount"), "₩2,000");
    assert_eq!(browser.text("/crumbs/0/location"), "list/deal.order");
    assert_eq!(browser.text("/facts/0/value"), "김가네");
    assert_eq!(browser.text("/facts/0/location"), "form/deal.partner/1");
    assert_eq!(browser.text("/lines/line_ids/1/cells/name"), "못");
    assert_eq!(browser.text("/stage"), "draft");
    // One button stands out, and what isn't possible isn't there.
    let main = browser.component("main", "run_confirm").unwrap();
    assert_eq!(main.str("variant"), Ok("primary"));
    let edit = browser.component("main", "edit").unwrap();
    assert!(
        edit.get("variant")
            .is_none_or(|it| it.as_str() != Some("primary"))
    );
    assert!(browser.component("main", "run_finish").is_none());
    assert!(browser.component("main", "run_hide_me").is_none());
    assert!(browser.component("main", "run_set_state").is_none());
    // It sends nothing back, and shows neither empty conditions nor secrets.
    assert!(browser.component("main", "reason").is_none());
    assert!(browser.component("main", "section_rush").is_none());
    assert!(browser.component("main", "secret").is_none());
    let columns = browser
        .component("main", "line_ids")
        .unwrap()
        .get("columns")
        .unwrap();
    assert!(!columns.to_string().contains("cost"));
    browser.save(env!("CARGO_TARGET_TMPDIR"), "form_reading")
}

#[test]
fn the_first_section_does_not_repeat_the_header() -> Res<()> {
    let office = Office::new()?;
    office.meanwhile(|tx| {
        let vals = vals! { "is_rush" => true, "note" => "D1", "reason" => "행사" };
        tx.write("deal.order", &[office.order], vals)
    })?;
    let mut browser = seen_by(&office, office.clerk)?;
    let first = children(&browser, "section_main");
    for told in ["name", "partner_id", "date"] {
        assert!(!first.iter().any(|id| id == told), "{told} in {first:?}");
    }
    for own in ["title", "currency_id"] {
        assert!(first.iter().any(|id| id == own), "no {own} in {first:?}");
    }
    // Only the first one: here the note is the same as the title by chance.
    assert_eq!(children(&browser, "section_rush"), ["note"]);
    // To change it, everything is in its place, and the header has no facts.
    browser.press_button("edit")?;
    assert!(browser.component("main", "partner_id").is_some());
    assert!(browser.data("main", "/facts").is_null());
    Ok(())
}

#[test]
fn the_header_tells_what_matters_now() -> Res<()> {
    const DUE: Module = Module {
        models: |_: &mut Builder| Ok(()),
        screens: |s: &mut Screens| {
            s.change_form("deal.order", |form| {
                form.fact_when("title", field("state").eq("draft"))
            });
        },
        admin: mui::no_screens,
    };
    let office = Office::with(&[MODULE, DUE])?;
    let facts = |browser: &Browser| browser.data("main", "/facts").to_string();
    let browser = seen_by(&office, office.clerk)?;
    assert!(facts(&browser).contains("첫 주문"));
    office.meanwhile(|tx| tx.set("deal.order", office.order, "state", "cancel"))?;
    let browser = seen_by(&office, office.clerk)?;
    assert!(!facts(&browser).contains("첫 주문"));
    // It has gone its way, so nothing asks to be changed.
    let edit = browser.component("main", "edit").unwrap();
    assert_ne!(edit.str("variant"), Ok("primary"));
    Ok(())
}

#[test]
fn a_record_belongs_to_a_list_that_has_it() -> Res<()> {
    let office = Office::new()?;
    let mut browser = office.browser()?;
    let order = office.order;
    for (is_rush, place, wanted) in [
        (
            true,
            format!("form/deal.order/{order}?from=deal.rush"),
            "deal.rush",
        ),
        (
            false,
            format!("form/deal.order/{order}?from=deal.rush"),
            "deal.order",
        ),
        (false, format!("form/deal.order/{order}"), "deal.order"),
    ] {
        let vals = vals! { "is_rush" => is_rush, "reason" => "행사" };
        office.meanwhile(|tx| tx.write("deal.order", &[order], vals))?;
        browser.go(&Place::Home)?;
        browser.visit(&place)?;
        let list = format!("list/{wanted}");
        assert_eq!(
            browser.text("/crumbs/0/location"),
            list,
            "{is_rush} {place}"
        );
    }
    Ok(())
}

#[test]
fn each_sees_what_the_groups_allow() -> Res<()> {
    let office = Office::new()?;
    office.meanwhile(|tx| {
        let vals = vals! { "secret" => "이윤 30%", "is_rush" => true, "reason" => "행사" };
        tx.write("deal.order", &[office.order], vals)
    })?;
    let boss = seen_by(&office, office.boss)?;
    assert_eq!(boss.text("/shown/secret"), "이윤 30%");
    assert_eq!(boss.text("/shown/reason"), "행사");
    let guest = seen_by(&office, office.guest)?;
    assert!(guest.component("main", "secret").is_none());
    assert!(!guest.data("main", "").to_string().contains("이윤"));
    assert!(guest.component("main", "edit").is_none());
    // The partner has a name here, but no page for a guest.
    assert_eq!(guest.text("/facts/0/value"), "김가네");
    assert!(guest.data("main", "/facts/0/location").is_null());
    Ok(())
}

#[test]
fn a_warning_brings_what_helps() -> Res<()> {
    let office = Office::new()?;
    let browser = seen_by(&office, office.clerk)?;
    assert!(browser.component("main", "warning").is_none());
    office.meanwhile(|tx| tx.set("deal.order", office.order, "is_rush", true))?;
    let mut browser = seen_by(&office, office.clerk)?;
    let notice = browser.component("main", "warning").unwrap();
    assert_eq!(notice.str("text"), Ok("급한 주문입니다."));
    browser.press_button("help")?;
    assert_eq!(browser.notice(), "확정했습니다.");
    assert!(browser.component("main", "help").is_none());
    Ok(())
}

#[test]
fn the_flow_is_the_same_from_every_document() -> Res<()> {
    let office = Office::new()?;
    let ids = office.meanwhile(|tx| {
        let mut ids = Vec::new();
        for (name, state, is_secret) in [
            ("C1", "done", false),
            ("C2", "cancel", false),
            ("C3", "draft", true),
            ("C4", "open", false),
        ] {
            let vals = vals! {
                "name" => name,
                "order_id" => office.order,
                "state" => state,
                "is_secret" => is_secret,
            };
            ids.push(tx.create("deal.delivery", vals)?);
        }
        Ok(ids)
    })?;
    let order = seen_by(&office, office.clerk)?;
    let docs = order.data("main", "/flow/1/docs");
    let titles = |docs: &Json| -> Vec<String> {
        let docs = docs.as_arr().unwrap().iter();
        docs.map(|doc| doc.str("title").unwrap().to_string())
            .collect()
    };
    assert_eq!(titles(&docs), ["C1", "C2", "C4"]);
    assert_eq!(order.text("/flow/1/status"), "active");
    let mut delivery = office.browser()?;
    delivery.go(&Place::form("deal.delivery", Some(ids[0])))?;
    assert_eq!(delivery.text("/flow/0/docs/0/title"), "D1");
    assert_eq!(
        titles(&delivery.data("main", "/flow/1/docs")),
        ["C1", "C2", "C4"]
    );
    assert_eq!(
        delivery.data("main", "/flow/1/docs/0/current").as_bool(),
        Some(true)
    );
    // One that was cancelled doesn't hold up the step.
    office.meanwhile(|tx| tx.set("deal.delivery", ids[3], "state", "done"))?;
    let order = seen_by(&office, office.clerk)?;
    assert_eq!(order.text("/flow/1/status"), "done");
    let boss = seen_by(&office, office.boss)?;
    assert_eq!(boss.text("/flow/1/status"), "active");
    assert_eq!(boss.data("main", "/flow/1/docs").as_arr().unwrap().len(), 4);
    // Deliveries are none of the guest's business, and the order alone is no flow.
    let guest = seen_by(&office, office.guest)?;
    assert!(guest.component("main", "flow").is_none());
    Ok(())
}

#[test]
fn a_mere_word_is_no_link() -> Res<()> {
    const WORDS: Module = Module {
        models: |_: &mut Builder| Ok(()),
        screens: |s: &mut Screens| s.change_form("deal.partner", FormView::no_links),
        admin: mui::no_screens,
    };
    let office = Office::with(&[MODULE, WORDS])?;
    let mut browser = seen_by(&office, office.clerk)?;
    assert_eq!(browser.text("/facts/0/value"), "김가네");
    assert_eq!(browser.text("/facts/0/location"), "");
    // Who knows where it is still gets there.
    browser.visit("form/deal.partner/1")?;
    assert_eq!(browser.text("/title"), "김가네");
    Ok(())
}

/// Bills follow deliveries, and hardly any order is ever called off.
const LONGER: Module = Module {
    models: |b: &mut Builder| {
        for (model, link, many) in [
            ("deal.bill", "bill_ids", "청구"),
            ("deal.return", "return_ids", "반품"),
        ] {
            b.model(model, many)
                .field("name", text("이름").required())
                .field("order_id", many2one("주문", "deal.order"))
                .title("name")
                .permit("deal.clerk", "crud", Domain::All)
                .done()?;
            b.extend("deal.order")
                .field(link, one2many(many, model, "order_id"))
                .done()?;
        }
        Ok(())
    },
    screens: |s: &mut Screens| {
        s.form(FormView::new("deal.bill"));
        s.form(FormView::new("deal.return"));
        s.change_form("deal.order", |mut form| {
            form.steps.retain(|step| step.id != "delivery");
            form.step(Step::new("delivery", "출고", "delivery_ids").hint("확정하면 보냅니다."))
                .step(Step::new("return", "반품", "return_ids"))
                .step(Step::new("bill", "청구", "bill_ids").hint("보낸 뒤에 청구합니다."))
        });
    },
    admin: mui::no_screens,
};

#[test]
fn the_flow_says_only_what_happened_and_what_comes() -> Res<()> {
    let office = Office::with(&[MODULE, LONGER])?;
    let steps = |browser: &Browser| -> Vec<String> {
        let flow = browser.data("main", "/flow");
        let steps = flow.as_arr().unwrap().iter();
        steps
            .map(|step| step.str("label").unwrap().to_string())
            .collect()
    };
    let new = |model: &'static str| {
        let vals = vals! { "name" => "X", "order_id" => office.order };
        office.meanwhile(|tx| tx.create(model, vals))
    };
    // An order on its own has nothing to show yet.
    let browser = seen_by(&office, office.clerk)?;
    assert!(browser.component("main", "flow").is_none());
    let delivery = new("deal.delivery")?;
    let browser = seen_by(&office, office.clerk)?;
    assert_eq!(steps(&browser), ["주문", "출고", "청구"]);
    new("deal.return")?;
    let browser = seen_by(&office, office.clerk)?;
    assert_eq!(steps(&browser), ["주문", "출고", "반품", "청구"]);
    // A service is billed without a delivery, so nobody waits for one.
    office.meanwhile(|tx| tx.delete("deal.delivery", &[delivery]))?;
    new("deal.bill")?;
    let browser = seen_by(&office, office.clerk)?;
    assert_eq!(steps(&browser), ["주문", "반품", "청구"]);
    Ok(())
}

#[test]
fn what_is_empty_is_named_once_at_the_end() -> Res<()> {
    let office = Office::new()?;
    let set = |vals: Vals| office.meanwhile(|tx| tx.write("deal.order", &[office.order], vals));
    let browser = seen_by(&office, office.clerk)?;
    assert!(browser.component("main", "due").is_none());
    let text = |browser: &Browser| {
        let line = browser.component("main", "empty").unwrap();
        line.str("text").unwrap().to_string()
    };
    assert!(text(&browser).contains("납기"), "{}", text(&browser));
    // A section in which there is nothing takes no room, but its condition still decides whether it is named.
    assert!(!text(&browser).contains("메모"), "{}", text(&browser));
    // A box without its tick is empty.
    assert!(text(&browser).contains("급함"), "{}", text(&browser));
    assert!(browser.component("main", "is_rush").is_none());
    set(vals! { "is_rush" => true, "reason" => "행사" })?;
    let browser = seen_by(&office, office.clerk)?;
    assert!(browser.component("main", "section_rush").is_none());
    assert!(browser.component("main", "is_rush").is_some());
    assert!(text(&browser).contains("메모"), "{}", text(&browser));
    set(vals! { "note" => "문 앞에" })?;
    let browser = seen_by(&office, office.clerk)?;
    assert_eq!(browser.text("/shown/note"), "문 앞에");
    assert!(!text(&browser).contains("메모"), "{}", text(&browser));
    Ok(())
}

#[test]
fn the_state_stands_there_once() -> Res<()> {
    let office = Office::new()?;
    let delivery = office.meanwhile(|tx| {
        let vals = vals! { "name" => "C1", "order_id" => office.order };
        tx.create("deal.delivery", vals)
    })?;
    let mut browser = office.browser()?;
    let place = Place::form("deal.delivery", Some(delivery));
    browser.go(&place)?;
    assert_eq!(browser.text("/stage"), "draft");
    // At the end of the way and off it, the line would only repeat the badge.
    for state in ["done", "cancel"] {
        office.meanwhile(|tx| tx.set("deal.delivery", delivery, "state", state))?;
        browser.go(&place)?;
        assert!(browser.component("main", "track").is_none());
        assert!(!browser.text("/badge/text").is_empty());
    }
    // A line that can be pressed stays, since it is how the state changes.
    office.meanwhile(|tx| tx.set("deal.order", office.order, "state", "done"))?;
    let browser = seen_by(&office, office.clerk)?;
    assert!(browser.component("main", "track").is_some());
    Ok(())
}

#[test]
fn a_state_that_a_document_may_skip_shows_only_while_it_lasts() -> Res<()> {
    let office = Office::new()?;
    let delivery = office.meanwhile(|tx| {
        let vals = vals! { "name" => "C1", "order_id" => office.order };
        tx.create("deal.delivery", vals)
    })?;
    let mut browser = office.browser()?;
    let ways = [
        ("draft", "초안 확정 완료 취소"),
        ("waiting", "초안 대기 확정 완료 취소"),
        ("open", "초안 확정 완료 취소"),
    ];
    for (state, way) in ways {
        office.meanwhile(|tx| tx.set("deal.delivery", delivery, "state", state))?;
        browser.go(&Place::form("deal.delivery", Some(delivery)))?;
        let stages = browser.data("main", "/stages");
        let labels: Vec<&str> = stages
            .as_arr()
            .unwrap_or_default()
            .iter()
            .filter_map(|stage| stage.get("label")?.as_str())
            .collect();
        assert_eq!(labels.join(" "), way, "{state}");
    }
    Ok(())
}

#[test]
fn an_edit_page_has_the_same_places() -> Res<()> {
    let office = Office::new()?;
    let mut browser = seen_by(&office, office.clerk)?;
    let reading = children(&browser, "section_main");
    browser.press_button("edit")?;
    let editing = children(&browser, "section_main");
    let both: Vec<&String> = editing.iter().filter(|id| reading.contains(id)).collect();
    assert_eq!(both, reading.iter().collect::<Vec<_>>());
    assert_eq!(browser.text("/title"), "D1 수정");
    let bar = browser.component("main", "bar").unwrap();
    assert!(bar.to_string().contains("save"));
    browser.press_button("discard")?;
    assert_eq!(browser.text("/title"), "D1");
    Ok(())
}

/// The deliveries of an order as a table, and an order that nobody may make a second time.
const DELIVERED: Module = Module {
    models: |b: &mut Builder| {
        b.extend("deal.order")
            .restrict("c", field("title").ne("하나뿐"))
            .done()
    },
    screens: |s: &mut Screens| {
        s.tones("deal.delivery", "state", &[("done", Tone::Good)]);
        s.change_form("deal.order", |form| {
            form.lines(
                Lines::new("delivery_ids", "출고 내역")
                    .columns(&["name", "state", "way"])
                    .readonly(),
            )
        });
    },
    admin: mui::no_screens,
};

#[test]
fn a_state_in_a_table_has_its_colour() -> Res<()> {
    let office = Office::with(&[MODULE, DELIVERED])?;
    office.meanwhile(|tx| {
        let delivery = vals! { "name" => "출고 1", "order_id" => office.order, "state" => "done" };
        tx.create("deal.delivery", delivery)
    })?;
    let browser = seen_by(&office, office.clerk)?;
    let table = browser.component("main", "delivery_ids").unwrap();
    let columns = table.get("columns").unwrap().as_arr().unwrap();
    let tones = |name: &str| -> Vec<Option<String>> {
        let is_wanted = |column: &&Json| column.get("field") == Some(&Json::from(name));
        let column = columns.iter().find(is_wanted).unwrap();
        let options = column.get("options").unwrap().as_arr().unwrap();
        let tone = |option: &Json| option.get("tone")?.as_str().map(|it| it.to_string());
        options.iter().map(tone).collect()
    };
    assert_eq!(tones("state").get(3), Some(&Some("good".to_string())));
    assert!(tones("way").iter().all(Option::is_none), "no state");
    Ok(())
}

#[test]
fn a_copy_is_offered_where_it_may_be_made() -> Res<()> {
    let office = Office::with(&[MODULE, DELIVERED])?;
    let browser = seen_by(&office, office.clerk)?;
    assert!(browser.component("main", "run_copy").is_some());
    office.meanwhile(|tx| tx.set("deal.order", office.order, "title", "하나뿐"))?;
    let browser = seen_by(&office, office.clerk)?;
    assert!(browser.component("main", "edit").is_some());
    assert!(browser.component("main", "run_copy").is_none());
    Ok(())
}
