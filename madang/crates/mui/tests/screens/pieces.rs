//! Addresses, data models and small helpers.

use mbase::{Date, Dec, Json, Res};
use mkernel::*;
use mui::Mode;
use mui::a2ui::{Tone, assign, token};
use mui::desk::{Desks, KeptList, OpenDialog};
use mui::format::{digits_of, due};
use mui::place::{FormPlace, ListPlace, ListQuery, Place, ReportPlace};
use mui::source::Source;

#[test]
fn an_address_leads_back_to_its_place() -> Res<()> {
    let places = [
        Place::Home,
        Place::list("sale.order"),
        Place::list_with("sale.order", &[]),
        Place::List(ListPlace {
            key: "sale.quote".to_string(),
            query: ListQuery {
                words: "김가네 & 50%?#/".to_string(),
                facets: Some(vec!["state:draft".to_string(), "mine".to_string()]),
                group: "date:month".to_string(),
                sort: "partner_id.name desc".to_string(),
                offset: 40,
                mode: Some(Mode::Board),
                kept: "7".to_string(),
                open: Vec::new(),
            },
        }),
        Place::parse("list/sale.order?sort=partner_id.name&facets=")?,
        Place::form("sale.order", Some(12)),
        Place::Form(FormPlace {
            model: "sale.order".to_string(),
            id: None,
            list: "sale.quote".to_string(),
        }),
        Place::Report(ReportPlace {
            key: "trial_balance".to_string(),
            params: vec![("until".to_string(), "2026-12-31".to_string())],
        }),
    ];
    for place in places {
        let location = place.location();
        assert!(!location.contains([' ', '#']), "{location}");
        assert_eq!(Place::parse(&location)?, place, "{location}");
    }
    assert_eq!(Place::list("sale.order").location(), "list/sale.order");
    // A path has points too.
    let Place::List(list) = Place::parse("list/sale.order?sort=partner_id.name")? else {
        panic!("not a list");
    };
    assert_eq!(list.query.sort, "partner_id.name");
    Ok(())
}

#[test]
fn a_wrong_address_is_no_place() {
    for location in [
        "list",
        "form/sale.order",
        "form/sale.order/0",
        "form/sale.order/-3",
        "form/sale.order/abc",
        "form/sale.order/99999999999999999999",
        "list/a?offset=-1",
        "list/a?view=cards",
        "list/a?q=%F",
        "list/a?q=%FF",
        "list/a?q",
        "report/a/b",
    ] {
        assert!(Place::parse(location).is_err(), "{location}");
    }
}

#[test]
fn a_source_says_where_to_search() -> Res<()> {
    for text in [
        "sale.order/partner_id",
        "sale.order/line_ids/product_id",
        "dialog:sale.cancel/reason_id",
        "dialog:sale.return/lines/product_id",
        "report:account.ledger/journal_id",
    ] {
        assert_eq!(Source::parse(text)?.text(), text);
    }
    for text in ["", "sale.order", "a/b/c/d", "dialog:x", "file:a/b"] {
        assert!(Source::parse(text).is_err(), "{text}");
    }
    Ok(())
}

#[test]
fn a_value_goes_where_its_path_says() -> Res<()> {
    let mut data = Json::parse(r#"{"rows":[{"id":"1"},{"id":"2"}],"a":1}"#)?;
    assign(&mut data, "/rows/1/id", Json::from("x"));
    assign(&mut data, "/new/deep", Json::from(true));
    assign(&mut data, &format!("/{}", token("a/b~c")), Json::from(2i64));
    // Items aren't added this way, and what isn't there can't be taken away.
    assign(&mut data, "/rows/5/id", Json::from("y"));
    assign(&mut data, "/none/at/all", Json::Null);
    assign(&mut data, "/a", Json::Null);
    let wanted = r#"{"rows":[{"id":"1"},{"id":"x"}],"new":{"deep":true},"a/b~c":2}"#;
    assert_eq!(data, Json::parse(wanted)?);
    assert_eq!(data.path("/a~1b~0c").and_then(|it| it.as_int()), Some(2));
    assign(&mut data, "", Json::from("all"));
    assert_eq!(data, Json::from("all"));
    Ok(())
}

#[test]
fn a_desk_belongs_to_its_session_and_forgets() -> Res<()> {
    let desks = Desks::default();
    let kept = |title: &str| KeptList {
        model: "shop.order".to_string(),
        domain: Domain::All,
        title: title.to_string(),
        from: Place::Home,
    };
    let first = desks.of(1).keep_list(kept("first"));
    assert_eq!(desks.of(1).list(&first)?.title, "first");
    assert!(desks.of(2).list(&first).is_err());
    let dialog = desks.of(1).open_dialog(OpenDialog {
        name: "shop.ask".to_string(),
        model: "shop.order".to_string(),
        ids: vec![1],
        args: Vals::new(),
        rows: Vec::new(),
        below: Place::Home,
    });
    assert_ne!(dialog, first);
    for number in 0..40 {
        desks.of(1).keep_list(kept(&number.to_string()));
    }
    assert!(desks.of(1).list(&first).is_err());
    assert_eq!(desks.of(1).dialog(&dialog)?.ids, [1]);
    desks.sweep(|session| session == 2);
    assert!(desks.of(1).dialog(&dialog).is_err());
    Ok(())
}

#[test]
fn a_date_says_how_much_time_is_left() -> Res<()> {
    let today = Date::from_ymd(2026, 12, 24)?;
    for (day, text, tone) in [
        (21, "3일 지남", Tone::Bad),
        (24, "오늘", Tone::Warn),
        (25, "내일", Tone::Neutral),
        (31, "7일 남음", Tone::Neutral),
    ] {
        let badge = due(Date::from_ymd(2026, 12, day)?, today);
        assert_eq!((badge.text.as_str(), badge.tone), (text, tone));
    }
    assert_eq!(digits_of(Dec::parse("0.01")?), 2);
    assert_eq!(digits_of(Dec::parse("10")?), 0);
    Ok(())
}

#[test]
fn a_decimal_shows_the_digits_that_it_has() -> Res<()> {
    let mut b = Builder::new();
    b.model("shop.item", "물건")
        .field("name", text("이름").required())
        .field("weight", decimal("무게"))
        .field("discount", decimal("할인율").digits(2))
        .done()?;
    let clock = mbase::Clock::fixed(mbase::DateTime::from_secs(0)?);
    let mut db = Db::in_memory(b.build()?, clock)?;
    db.run(&Ctx::system(), |tx| {
        for (typed, weight, discount) in [
            ("12000", "12,000", "12,000"),
            ("0.125", "0.125", "0.13"),
            ("-1.5", "-1.5", "-1.5"),
        ] {
            let typed = Dec::parse(typed)?;
            let vals = vals! { "name" => "쌀", "weight" => typed, "discount" => typed };
            let item = tx.create("shop.item", vals)?;
            let shown = mui::format::text(tx, "shop.item", item, "weight")?;
            assert_eq!(shown, weight);
            let shown = mui::format::text(tx, "shop.item", item, "discount")?;
            assert_eq!(shown, discount);
        }
        Ok(())
    })
}
