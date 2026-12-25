//! What a component sends is what the server understands.

use mbase::{Json, Res};
use mui::a2ui::{ActionName, Event, Wire, assign};
use mui::act::{self, Act, Change, Move, Run, Target, What};
use mui::place::Place;
use mui::{Mode, paths};

/// Sends an event as the browser does: paths become what is in the data model, and the component adds its own keys.
fn sent(event: Event, data: &Json, adds: &[(&str, &str)]) -> Res<Act> {
    let event = event.json();
    let mut context = Json::Obj(Vec::new());
    if let Some(fields) = event.path("/event/context").and_then(|it| it.as_obj()) {
        for (name, value) in fields {
            let value = match value.get("@path").and_then(|path| path.as_str()) {
                Some(path) => data.path(path).cloned().unwrap_or(Json::Null),
                None => value.clone(),
            };
            assign(&mut context, &format!("/{name}"), value);
        }
    }
    for (name, value) in adds {
        assign(&mut context, &format!("/{name}"), Json::from(*value));
    }
    let name = event.path("/event/name").and_then(|it| it.as_str());
    Act::read(name.unwrap(), &context)
}

#[test]
fn a_list_event_brings_the_choices_of_the_user() -> Res<()> {
    let here = Place::parse("list/sale.order?facets=mine&view=board&kept=3")?;
    let mut data = Json::Obj(Vec::new());
    let words = |texts: &[&str]| -> Vec<String> { texts.iter().map(|it| it.to_string()).collect() };
    assign(&mut data, paths::list_words().path(), Json::from("김"));
    assign(
        &mut data,
        paths::list_facets().path(),
        words(&["state:draft"]).json(),
    );
    assign(
        &mut data,
        paths::list_sort().path(),
        Json::from("date desc"),
    );
    assign(&mut data, paths::list_offset().path(), 40usize.json());
    assign(&mut data, paths::list_open().path(), words(&["7"]).json());
    assign(
        &mut data,
        paths::list_selection().path(),
        words(&["5", "6"]).json(),
    );

    let act = sent(act::query(&here), &data, &[])?;
    assert_eq!(act.what, What::Query);
    let Place::List(list) = &act.here else {
        panic!("{:?}", act.here);
    };
    // The user has changed the facet since the screen was built. The rest is as it was.
    assert_eq!(list.query.facets, Some(words(&["state:draft"])));
    assert_eq!((list.query.words.as_str(), list.query.offset), ("김", 40));
    assert_eq!(list.query.mode, Some(Mode::Board));
    assert_eq!(list.query.kept, "3");
    assert_eq!(list.query.open, words(&["7"]));

    let act = sent(act::run_rows(&here, "confirm"), &data, &[])?;
    let wanted = Run {
        on: Target::Rows(vec![5, 6]),
        action: "confirm".to_string(),
        value: String::new(),
    };
    assert_eq!(act.what, What::Run(wanted));

    let adds = [
        ("id", "5"),
        ("from", "draft"),
        ("to", "open"),
        ("after", ""),
    ];
    let act = sent(act::card(&here), &data, &adds)?;
    let wanted = Move {
        card: 5,
        from: "draft".to_string(),
        to: "open".to_string(),
        after: None,
        is_confirmed: false,
    };
    assert_eq!(act.what, What::Move(wanted.clone()));
    // The answer to a question comes from a dialog, where nothing is known of the list.
    let act = sent(act::answer_card(&here, &wanted), &Json::Null, &[])?;
    let answered = Move {
        is_confirmed: true,
        ..wanted
    };
    assert_eq!((act.here, act.what), (here.clone(), What::Move(answered)));
    let act = sent(act::view(&here), &data, &[("view", "chart")])?;
    assert_eq!(act.what, What::View(Mode::Chart));
    let picked = sent(
        act::pick(&here),
        &data,
        &[("category", "1"), ("series", "2")],
    )?;
    assert!(matches!(picked.what, What::Pick { .. }));
    let act = sent(act::row(&here), &data, &[("id", "9")])?;
    assert_eq!(
        act.what,
        What::Row {
            id: "9".to_string(),
            cell: String::new()
        }
    );
    Ok(())
}

#[test]
fn a_report_event_brings_the_answers() -> Res<()> {
    let here = Place::parse("report/ledger?until=2026-01-01")?;
    let data = Json::parse(
        r#"{"answers":{"until":"2026-12-31","all":true,"none":false,
            "journal":{"id":"4","label":"매출"},"tags":[{"id":"1"},{"id":"2"}]}}"#,
    )?;
    let act = sent(act::query(&here), &data, &[])?;
    let Place::Report(report) = &act.here else {
        panic!("{:?}", act.here);
    };
    let answers = ["until", "all", "none", "journal", "tags"].map(|name| report.param(name));
    assert_eq!(answers, ["2026-12-31", "true", "", "4", "1,2"]);
    Ok(())
}

#[test]
fn a_form_event_says_what_was_changed() -> Res<()> {
    let here = Place::form("sale.order", Some(12));
    let none = Json::Null;
    let act = sent(act::change(&here, "partner_id"), &none, &[])?;
    assert_eq!(act.here, here);
    let wanted = Change {
        field: "partner_id".to_string(),
        ..Change::default()
    };
    assert_eq!(act.what, What::Change(wanted));
    // `LineItems` uses `field` for the cell.
    let adds = [("row", "new_1"), ("field", "product_id"), ("op", "set")];
    let act = sent(act::change_lines(&here, "line_ids"), &none, &adds)?;
    let wanted = Change {
        field: "line_ids".to_string(),
        row: "new_1".to_string(),
        cell: "product_id".to_string(),
        op: "set".to_string(),
    };
    assert_eq!(act.what, What::Change(wanted));

    let act = sent(act::run(&here, "set_stage"), &none, &[("value", "3")])?;
    let wanted = Run {
        on: Target::Record,
        action: "set_stage".to_string(),
        value: "3".to_string(),
    };
    assert_eq!(act.what, What::Run(wanted));
    let act = sent(act::submit(&here, "8", "cancel"), &none, &[])?;
    let wanted = What::Submit {
        dialog: "8".to_string(),
        action: "cancel".to_string(),
    };
    assert_eq!((act.here, act.what), (here.clone(), wanted));
    for (event, what) in [
        (act::edit(&here), What::Edit),
        (act::new(&here), What::New),
        (act::save(&here), What::Save),
        (act::discard(&here), What::Discard),
    ] {
        assert_eq!(sent(event, &none, &[])?.what, what);
    }
    let act = sent(act::post(&here), &none, &[("text", "확인")])?;
    assert_eq!(act.what, What::Post("확인".to_string()));
    Ok(())
}

#[test]
fn the_other_events_come_back_too() -> Res<()> {
    let none = Json::Null;
    let adds = [("id", "5"), ("action", "confirm")];
    let act = sent(act::run_queue("sale.confirm"), &none, &adds)?;
    let on = Target::Queue {
        queue: "sale.confirm".to_string(),
        id: 5,
    };
    assert_eq!(act.here, Place::Home);
    assert!(matches!(act.what, What::Run(run) if run.on == on && run.action == "confirm"));
    let to = Place::list("sale.order");
    let act = sent(act::go(&to), &none, &[])?;
    assert_eq!(act.what, What::Go(to.clone()));
    let act = sent(act::command(), &none, &[("id", "list/sale.order")])?;
    assert_eq!(act.what, What::Go(to));
    assert_eq!(
        sent(act::close_dialog(), &none, &[])?.what,
        What::CloseDialog
    );
    assert_eq!(sent(act::logout(), &none, &[])?.what, What::Logout);
    let typed = [("login", "kim"), ("password", "secret")];
    let act = sent(act::login_again(), &none, &typed)?;
    assert!(!format!("{act:?}").contains("secret"));
    assert!(matches!(act.what, What::Login(login) if login.is_again && login.password == "secret"));
    // Every name of the catalog has a meaning.
    assert_eq!(
        ActionName::parse("auth.logout"),
        Some(ActionName::AuthLogout)
    );
    Ok(())
}
