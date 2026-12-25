//! The inputs of dialogs and reports, and what comes back from them.

use crate::shop::with_orders;
use mbase::{Dec, Json, Res};
use mkernel::*;
use mui::a2ui::{Column, SurfaceId, Ui, Wire};
use mui::answers::{Asker, inputs, read, read_place, start};
use mui::password::Secrets;
use mui::place::{Place, ReportPlace};
use mui::{Param, paths};

fn params() -> Vec<Param> {
    vec![
        Param::text("why", "이유").required(),
        Param::number("rate", "비율", 1).default(Dec::from(10)),
        Param::date("day", "날짜").default_with(tomorrow),
        Param::choice("how", "방법", &[("all", "모두"), ("some", "일부")]).default("all"),
        Param::check("keep", "남기기"),
        Param::record("order", "주문", "shop.order").limit_to(field("state").eq("open")),
        Param::records("orders", "주문들", "shop.order"),
        Param::table(
            "lines",
            "품목",
            vec![
                Param::text("name", "이름"),
                Param::number("count", "수량", 0),
            ],
        ),
    ]
}

fn tomorrow(tx: &mut Tx) -> Res<Input> {
    Ok(Input::from(tx.today().add_days(1)?))
}

/// The answers of a user who changes nothing: what the inputs show is read back.
#[test]
fn what_the_inputs_show_can_be_read() -> Res<()> {
    let (app, clerk) = with_orders()?;
    app.run(&Ctx::user(clerk), |tx| {
        let open = tx.find("shop.order", field("state").eq("open"))?.unwrap();
        let all = tx.search("shop.order", Domain::All)?;
        let row = Cmd::Create(vals! { "id" => 7, "name" => "책상", "count" => 3 });
        let given = vals! {
            "why" => "그냥",
            "order" => Value::Ref(open),
            "orders" => all.clone(),
            "lines" => vec![row],
            "hidden" => 1,
        };
        let values = start(tx, &params(), given)?;
        assert_eq!(values.int("hidden")?, 1);

        let mut ui = Ui::new();
        let ids = inputs(
            &mut ui,
            tx,
            Asker::Dialog("shop.ask"),
            &params(),
            &values,
            None,
        )?;
        let surface = ui.surface(SurfaceId::Dialog, Column::new(ids));
        let answers = surface.data.path(paths::answers().path()).unwrap();
        let found = read(tx, &params(), answers, &Secrets::default())?;
        assert_eq!(found.errors.0, []);
        let vals = found.vals;
        assert_eq!(vals.text("why"), "그냥");
        assert_eq!(vals.dec("rate")?, Dec::from(10));
        assert_eq!(vals.date("day")?.to_string(), "2026-12-25");
        assert_eq!(vals.text("how"), "all");
        assert!(!vals.flag("keep"));
        assert_eq!(vals.link("order")?, open);
        assert_eq!(vals.value("orders"), Value::Refs(all));
        let rows = vals.rows("lines");
        assert_eq!(
            (rows[0].int("id")?, rows[0].text("name")),
            (7, "책상".to_string())
        );
        assert_eq!(rows[0].dec("count")?, Dec::from(3));
        Ok(())
    })
}

#[test]
fn a_wrong_answer_names_its_input() -> Res<()> {
    let (app, clerk) = with_orders()?;
    app.run(&Ctx::user(clerk), |tx| {
        let draft = tx.find("shop.order", field("name").eq("A1"))?.unwrap();
        let answers = Json::parse(&format!(
            r#"{{"why":" ","rate":"1.25","day":"2026-02-30","how":"none",
                "order":{{"id":"{draft}"}},"orders":[{{"id":"999"}}]}}"#
        ))?;
        let found = read(tx, &params(), &answers, &Secrets::default())?;
        let names: Vec<&str> = found
            .errors
            .0
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(names, ["why", "rate", "day", "how", "order", "orders"]);
        assert!(found.errors.json().str("why")?.contains("이유"));
        Ok(())
    })
}

#[test]
fn a_number_without_an_end_and_a_record_a_thousand_times() -> Res<()> {
    let (app, clerk) = with_orders()?;
    app.run(&Ctx::user(clerk), |tx| {
        let order = tx.find("shop.order", Domain::All)?.unwrap();
        let picked = format!(r#"{{"id":"{order}"}}"#);
        let answers = Json::parse(&format!(
            r#"{{"why":"그냥","rate":"99999999999999999999","orders":[{}]}}"#,
            vec![picked; 1_000].join(",")
        ))?;
        let found = read(tx, &params(), &answers, &Secrets::default())?;
        let errors = found.errors.json();
        assert!(errors.str("rate")?.contains("너무 큽니다"), "{errors}");
        assert_eq!(found.errors.0.len(), 1);
        assert_eq!(found.vals.value("orders"), Value::Refs(vec![order]));
        Ok(())
    })
}

#[test]
fn an_address_without_answers_uses_the_defaults() -> Res<()> {
    let (app, clerk) = with_orders()?;
    app.run(&Ctx::user(clerk), |tx| {
        let params = vec![
            Param::date("day", "날짜").required().default_with(tomorrow),
            Param::check("keep", "남기기").default(true),
        ];
        let empty = read_place(tx, &params, &ReportPlace::default())?;
        assert_eq!(empty.vals.date("day")?.to_string(), "2026-12-25");
        assert!(empty.vals.flag("keep") && empty.errors.0.is_empty());
        let Place::Report(place) = Place::parse("report/a?day=&keep=")? else {
            panic!("not a report");
        };
        let cleared = read_place(tx, &params, &place)?;
        assert!(!cleared.vals.flag("keep"));
        assert_eq!(cleared.errors.0.len(), 1);
        Ok(())
    })
}
