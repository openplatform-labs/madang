//! The screens with the program and its demo behind them.

use crate::setup::dec;
use app_stock::{MANAGER, USER, check, demo};
use mbase::{Json, Res};
use mkernel::*;
use mui::App;
use mui::testing::{Browser, user};

/// The program with the demo, a person who works in the warehouse and one who runs it.
fn office() -> Res<(App, i64, i64)> {
    let app = mui::testing::open(&[app_base::MODULE, app_stock::MODULE])?;
    app.run(&Ctx::system(), demo::load)?;
    let keeper = user(&app, "keeper", &[USER])?;
    let boss = user(&app, "boss", &[MANAGER])?;
    Ok((app, keeper, boss))
}

fn find(app: &App, model: &str, domain: Domain) -> Res<i64> {
    let found = app.run(&Ctx::system(), |tx| tx.find(model, domain))?;
    found.ok_or_else(|| mbase::Error::Bug(format!("no such {model}")))
}

fn read(app: &App, id: i64, name: &str) -> Res<String> {
    app.run(&Ctx::system(), |tx| tx.text("stock.transfer", id, name))
}

/// The open transfer of the demo for this partner that is due today or before.
fn due(app: &App, kind: &str, partner: &str) -> Res<i64> {
    let due = field("kind")
        .eq(kind)
        .and(field("partner_id.code").eq(partner))
        .and(field("state").is_in(["ready", "partial"]));
    find(app, "stock.transfer", due)
}

fn text(browser: &Browser, surface: &str, path: &str) -> String {
    let value = browser.data(surface, path);
    value.as_str().unwrap_or("").to_string()
}

fn rows(browser: &Browser, path: &str) -> usize {
    browser.data("main", path).as_arr().unwrap_or(&[]).len()
}

fn sound(app: &App) -> Res<()> {
    app.run(&Ctx::system(), check::invariants)
}

const FOLDER: &str = env!("CARGO_TARGET_TMPDIR");

#[test]
fn everybody_sees_what_is_theirs() -> Res<()> {
    let (app, keeper, boss) = office()?;
    let mut keeper = Browser::of(&app, keeper)?;
    let mut boss = Browser::of(&app, boss)?;
    for list in [
        "stock.out",
        "stock.in",
        "stock.transfer",
        "stock.move.line",
        "stock.quant",
        "stock.reorder",
        "stock.lot",
        "stock.count",
        "stock.warehouse",
        "stock.location",
        "product.product",
    ] {
        keeper.visit(&format!("list/{list}"))?;
        assert!(rows(&keeper, "/rows") > 0, "{list} is empty");
        keeper.save(FOLDER, &format!("list_{list}"))?;
    }
    keeper.visit("list/stock.value")?;
    assert!(keeper.component("main", "table").is_none());
    boss.visit("list/stock.value")?;
    assert!(rows(&boss, "/rows") > 0);
    boss.save(FOLDER, "list_stock.value")?;
    for place in [
        "list/stock.out?view=board",
        "list/stock.out?view=chart",
        "list/stock.transfer?view=chart",
        "list/stock.quant?view=board",
        "list/stock.quant?view=chart",
    ] {
        keeper.visit(place)?;
        assert_eq!(text(&keeper, "main", "/notice"), "", "{place}");
        let name = place.replace(['/', '?', '='], "_");
        keeper.save(FOLDER, &name)?;
    }
    boss.visit("list/stock.value?view=chart")?;
    boss.save(FOLDER, "chart_stock.value")
}

#[test]
fn the_forms_open() -> Res<()> {
    let (app, keeper, boss) = office()?;
    let mut keeper = Browser::of(&app, keeper)?;
    let mut boss = Browser::of(&app, boss)?;
    for model in [
        "stock.transfer",
        "stock.move",
        "stock.move.line",
        "stock.quant",
        "stock.lot",
        "stock.count",
        "stock.reorder",
        "stock.warehouse",
        "stock.location",
        "product.product",
        "product.template",
    ] {
        let id = find(&app, model, Domain::All)?;
        for (browser, who) in [(&mut keeper, "keeper"), (&mut boss, "boss")] {
            browser.visit(&format!("form/{model}/{id}"))?;
            assert_ne!(text(browser, "main", "/title"), "", "{model} for {who}");
            browser.save(FOLDER, &format!("form_{model}_{who}"))?;
        }
    }
    let entry = find(&app, "stock.value", Domain::All)?;
    boss.visit(&format!("form/stock.value/{entry}"))?;
    boss.save(FOLDER, "form_stock.value")
}

/// The columns of a table on the page.
fn columns(browser: &Browser, id: &str) -> Vec<String> {
    let table = browser.component("main", id);
    let columns = table
        .and_then(|it| it.get("columns"))
        .and_then(Json::as_arr);
    let names = columns.unwrap_or(&[]).iter();
    names
        .filter_map(|it| it.str("field").ok().map(str::to_string))
        .collect()
}

#[test]
fn boxes_on_the_paper_and_reams_on_the_shelf() -> Res<()> {
    let (app, keeper, _) = office()?;
    let [reams, boxes] = app.run(&Ctx::system(), |tx| {
        let paper = field("code").eq("PAP-A4-75");
        let paper = tx.find("product.product", paper)?;
        let box_of_5 = tx.find("uom.uom", field("name").eq("박스(5권)"))?;
        let mut made = Vec::new();
        for unit in [None, box_of_5] {
            let mut line = vals! { "product_id" => paper, "quantity" => 2 };
            if let Some(unit) = unit {
                line.put("unit_id", unit);
            }
            let vals = vals! { "kind" => "in", "move_ids" => vec![Cmd::Create(line)] };
            made.push(tx.create("stock.transfer", vals)?);
        }
        <[i64; 2]>::try_from(made).map_err(|_| mbase::Error::Bug("two".into()))
    })?;
    let mut browser = Browser::of(&app, keeper)?;
    for (transfer, is_converted) in [(reams, false), (boxes, true)] {
        browser.visit(&format!("form/stock.transfer/{transfer}"))?;
        browser.press("main", "run_confirm", "action", &[])?;
        browser.press("main", "run_complete", "action", &[])?;
        // What was counted is told in reams, so the table says so where the paper has boxes.
        let shown = columns(&browser, "move_ids");
        assert!(shown.contains(&"done".to_string()), "{shown:?}");
        assert_eq!(shown.contains(&"product_unit_id".to_string()), is_converted);
        assert!(columns(&browser, "line_ids").contains(&"unit_id".to_string()));
    }
    assert_eq!(text(&browser, "main", "/lines/move_ids/0/cells/done"), "10");
    Ok(())
}

#[test]
fn what_is_there_goes_out_in_two_actions() -> Res<()> {
    let (app, keeper, _) = office()?;
    let mut browser = Browser::of(&app, keeper)?;
    let sale = due(&app, "out", "DC02")?;
    // One to open it and one to complete it.
    browser.visit(&format!("form/stock.transfer/{sale}"))?;
    browser.press("main", "run_complete", "action", &[])?;
    assert!(!browser.has("dialog"));
    assert_eq!(browser.notice(), "완료했습니다.");
    assert_eq!(read(&app, sale, "state")?, "done");
    browser.save(FOLDER, "task_complete")?;
    sound(&app)
}

#[test]
fn what_was_really_picked_is_written_in_one_dialog() -> Res<()> {
    let (app, keeper, _) = office()?;
    let mut browser = Browser::of(&app, keeper)?;
    let sale = due(&app, "out", "DC06")?;
    browser.visit(&format!("form/stock.transfer/{sale}"))?;
    // Some of it is missing, so the same button asks. It starts with what is there.
    browser.press("main", "run_complete", "action", &[])?;
    assert!(browser.has("dialog"));
    assert_eq!(
        text(&browser, "dialog", "/answers/moves/0/cells/quantity"),
        "60"
    );
    assert_eq!(
        text(&browser, "dialog", "/answers/moves/1/cells/quantity"),
        "30"
    );
    browser.put(
        "dialog",
        "/answers/moves/1/cells/quantity",
        Json::from("25"),
    );
    browser.save(FOLDER, "dialog_complete")?;
    browser.press("dialog", "run_complete", "action", &[])?;
    assert!(!browser.has("dialog"), "{}", browser.data("dialog", ""));
    assert!(
        browser.notice().contains("(으)로 남겼습니다"),
        "{}",
        browser.notice()
    );
    let rest = find(&app, "stock.transfer", field("backorder_of_id").eq(sale))?;
    app.run(&Ctx::system(), |tx| {
        let mut left = Vec::new();
        for id in tx.links("stock.transfer", rest, "move_ids")? {
            left.push(tx.dec("stock.move", id, "needed")?);
        }
        assert_eq!(left, [dec("20")?, dec("5")?]);
        Ok(())
    })?;
    sound(&app)
}

#[test]
fn numbers_are_written_when_goods_arrive() -> Res<()> {
    let (app, keeper, _) = office()?;
    let mut browser = Browser::of(&app, keeper)?;
    let arrival = due(&app, "in", "DV04")?;
    browser.visit(&format!("form/stock.transfer/{arrival}"))?;
    browser.press("main", "run_complete", "action", &[])?;
    assert!(browser.has("dialog"));
    let lots = "/answers/moves/0/cells/lots";
    // Without numbers it doesn't go, and says why where one looks.
    browser.press("dialog", "run_complete", "action", &[])?;
    assert!(browser.has("dialog"));
    let shown = browser.data("dialog", "").to_string();
    assert!(shown.contains("로트·일련번호를 적으십시오"), "{shown}");
    browser.put("dialog", lots, Json::from("N1, N2,N3 ,N4"));
    browser.put("dialog", "/answers/moves/0/cells/quantity", Json::from("4"));
    browser.save(FOLDER, "dialog_complete_lots")?;
    browser.press("dialog", "run_complete", "action", &[])?;
    assert!(!browser.has("dialog"), "{}", browser.data("dialog", ""));
    let new = field("name").is_in(["N1", "N2", "N3", "N4"]);
    let count = app.run(&Ctx::system(), |tx| tx.count("stock.lot", new))?;
    assert_eq!(count, 4);
    sound(&app)
}

#[test]
fn a_customer_brings_something_back() -> Res<()> {
    let (app, keeper, _) = office()?;
    let mut browser = Browser::of(&app, keeper)?;
    let done = field("kind")
        .eq("out")
        .and(field("state").eq("done"))
        .and(field("partner_id.code").eq("DC01"));
    let sale = find(&app, "stock.transfer", done)?;
    browser.visit(&format!("form/stock.transfer/{sale}"))?;
    browser.press("main", "run_return", "action", &[])?;
    assert!(browser.has("dialog"));
    browser.put("dialog", "/answers/moves/0/cells/quantity", Json::from("3"));
    for row in ["1", "2"] {
        let path = format!("/answers/moves/{row}/cells/quantity");
        browser.put("dialog", &path, Json::from(""));
    }
    browser.save(FOLDER, "dialog_return")?;
    browser.press("dialog", "run_return", "action", &[])?;
    // The way back is open now, and completing it is one more click.
    let back = find(&app, "stock.transfer", field("return_of_id").eq(sale))?;
    assert_eq!(browser.location(), format!("form/stock.transfer/{back}"));
    browser.press("main", "run_complete", "action", &[])?;
    assert_eq!(read(&app, back, "state")?, "done");
    sound(&app)
}

#[test]
fn the_shelf_is_counted_and_the_manager_agrees() -> Res<()> {
    let (app, keeper, boss) = office()?;
    let mut keeper = Browser::of(&app, keeper)?;
    let tape = find(&app, "stock.quant", field("product_id.code").eq("PCK-TP-K"))?;
    keeper.visit(&format!("form/stock.quant/{tape}"))?;
    keeper.press("main", "run_count", "action", &[])?;
    let shown = keeper.data("dialog", "/answers").to_string();
    // Who counts must not see what the books say.
    assert!(
        shown.contains("종이 포장 테이프") && !shown.contains("48"),
        "{shown}"
    );
    keeper.save(FOLDER, "dialog_count")?;
    keeper.put(
        "dialog",
        "/answers/counts/0/cells/counted",
        Json::from("46"),
    );
    keeper.press("dialog", "run_count", "action", &[])?;
    assert!(
        keeper.notice().contains("관리자가 확정하면"),
        "{}",
        keeper.notice()
    );
    let count = find(
        &app,
        "stock.count",
        field("product_id.code")
            .eq("PCK-TP-K")
            .and(field("state").eq("counted")),
    )?;
    keeper.visit("list/stock.count")?;
    let list = keeper.data("main", "/rows").to_string();
    assert!(
        list.contains("\"46 (-2)\"") && list.contains("\"246 (-4)\""),
        "{list}"
    );
    keeper.visit(&format!("form/stock.count/{count}"))?;
    assert!(keeper.component("main", "run_post").is_none());
    let mut boss = Browser::of(&app, boss)?;
    boss.visit(&format!("form/stock.count/{count}"))?;
    boss.press("main", "run_post", "action", &[])?;
    let left = app.run(&Ctx::system(), |tx| tx.dec("stock.quant", tape, "quantity"))?;
    assert_eq!(left, dec("46")?);
    sound(&app)
}

#[test]
fn goods_are_moved_and_scrapped_from_where_they_are_seen() -> Res<()> {
    let (app, keeper, _) = office()?;
    let mut browser = Browser::of(&app, keeper)?;
    let boxes = find(&app, "stock.quant", field("product_id.code").eq("PCK-BX-M"))?;
    let dock = find(&app, "stock.location", field("name").eq("D 검수 대기"))?;
    let place = format!("form/stock.quant/{boxes}");
    browser.visit(&place)?;
    browser.press("main", "run_move", "action", &[])?;
    // It offers all that is free.
    assert_eq!(text(&browser, "dialog", "/answers/quantity"), "250");
    browser.put("dialog", "/answers/quantity", Json::from("50"));
    let target = Json::obj(vec![
        ("id", Json::from(dock.to_string())),
        ("label", Json::from("-")),
    ]);
    browser.put("dialog", "/answers/target_id", target);
    browser.press("dialog", "run_move", "action", &[])?;
    assert!(!browser.has("dialog"), "{}", browser.data("dialog", ""));
    let notice = browser.notice();
    assert!(notice.starts_with("옮겼습니다. 번호는 MV"), "{notice}");
    browser.press("main", "run_scrap", "action", &[])?;
    browser.put("dialog", "/answers/quantity", Json::from("201"));
    browser.put("dialog", "/answers/note", Json::from("젖음"));
    browser.press("dialog", "run_scrap", "action", &[])?;
    let shown = browser.data("dialog", "").to_string();
    assert!(shown.contains("이 위치에 200만 있습니다"), "{shown}");
    browser.save(FOLDER, "dialog_scrap")?;
    browser.put("dialog", "/answers/quantity", Json::from("4"));
    browser.press("dialog", "run_scrap", "action", &[])?;
    let left = app.run(&Ctx::system(), |tx| {
        tx.dec("stock.quant", boxes, "quantity")
    })?;
    assert_eq!(left, dec("196")?);
    sound(&app)
}

#[test]
fn a_transfer_is_written_by_hand() -> Res<()> {
    let (app, keeper, _) = office()?;
    let mut browser = Browser::of(&app, keeper)?;
    browser.visit("form/stock.transfer/new?kind=out")?;
    browser.save(FOLDER, "form_new_transfer")?;
    let paper = find(&app, "product.product", field("code").eq("PAP-A4-80"))?;
    let line = Json::obj(vec![
        ("id", Json::from("new_1")),
        ("kind", Json::from("item")),
        (
            "cells",
            Json::obj(vec![
                (
                    "product_id",
                    Json::obj(vec![
                        ("id", Json::from(paper.to_string())),
                        ("label", Json::from("-")),
                    ]),
                ),
                ("quantity", Json::from("7")),
            ]),
        ),
    ]);
    browser.put("main", "/draft/move_ids", Json::Arr(vec![line]));
    let adds = [("row", "new_1"), ("field", ""), ("op", "add")];
    browser.press("main", "move_ids", "onChange", &adds)?;
    // The line says at once how much there is.
    let cells = browser.data("main", "/draft/move_ids/0/cells").to_string();
    assert!(cells.contains("20"), "{cells}");
    browser.press("main", "save", "action", &[])?;
    assert_eq!(browser.notice(), "저장했습니다.");
    browser.press("main", "run_confirm", "action", &[])?;
    let made = field("move_ids.product_id")
        .eq(paper)
        .and(field("state").eq("ready"));
    let made = find(&app, "stock.transfer", made)?;
    assert_eq!(browser.location(), format!("form/stock.transfer/{made}"));
    sound(&app)
}

#[test]
fn the_reports_add_up() -> Res<()> {
    let (app, keeper, boss) = office()?;
    let mut boss = Browser::of(&app, boss)?;
    boss.visit("report/stock.ledger?since=2026-10-01&until=2026-12-24")?;
    assert!(rows(&boss, "/rows") >= 24);
    // Quantities have only the digits that they need.
    assert_eq!(text(&boss, "main", "/rows/0/cells/c3"), "70");
    boss.save(FOLDER, "report_stock.ledger")?;
    let worth = app.run(&Ctx::system(), |tx| {
        let company = tx.xid("base.company")?;
        let today = tx.today();
        tx.in_company(Some(company), |tx| app_stock::value::value_at(tx, today))
    })?;
    let shown = text(&boss, "main", "/totals/c9").replace(['₩', ','], "");
    assert_eq!(dec(&shown)?, worth);
    let mut keeper = Browser::of(&app, keeper)?;
    keeper.visit("report/stock.forecast")?;
    assert!(rows(&keeper, "/rows") >= 24);
    keeper.save(FOLDER, "report_stock.forecast")?;
    let boxes = find(&app, "product.product", field("code").eq("PCK-BX-L"))?;
    keeper.visit(&format!("report/stock.forecast?product={boxes}"))?;
    // What is there, 150 that come today and 200 that go in some days.
    let left: Vec<String> = (0..rows(&keeper, "/rows"))
        .map(|row| text(&keeper, "main", &format!("/rows/{row}/cells/c5")))
        .collect();
    assert_eq!(left, ["120", "270", "70"]);
    keeper.save(FOLDER, "report_stock.forecast_product")
}

#[test]
fn the_day_starts_with_what_is_due() -> Res<()> {
    let (app, keeper, boss) = office()?;
    let mut keeper = Browser::of(&app, keeper)?;
    keeper.visit("home")?;
    let titles = |browser: &Browser, queue: &str, what: &str| -> Vec<String> {
        (0..rows(browser, &format!("/queues/{queue}/items")))
            .map(|item| {
                text(
                    browser,
                    "main",
                    &format!("/queues/{queue}/items/{item}/{what}"),
                )
            })
            .collect()
    };
    // The late one first. What waits for goods altogether can't be done, so it isn't here.
    let when = titles(&keeper, "stock.out", "due/text");
    assert_eq!(when, ["1일 지남", "오늘", "오늘", "오늘"]);
    let first = &titles(&keeper, "stock.out", "sub")[0];
    assert!(
        first.starts_with("달팽이언덕 카페 · 택배 상자 소"),
        "{first}"
    );
    assert_eq!(titles(&keeper, "stock.in", "due/text"), ["오늘"]);
    let short = titles(&keeper, "stock.short", "sub");
    assert_eq!(
        short.first().map(String::as_str),
        Some("주문할 수량 50 권(500장) · 본사 창고")
    );
    // What the machines on their shelf come to is to be counted. The worth of it all is for the manager.
    assert_eq!(text(&keeper, "main", "/stats/stock.tally/value"), "7건");
    assert_eq!(keeper.data("main", "/stats/stock.value"), Json::Null);
    keeper.save(FOLDER, "home_keeper")?;
    let mut boss = Browser::of(&app, boss)?;
    boss.visit("home")?;
    let worth = text(&boss, "main", "/stats/stock.value/value");
    assert!(worth.starts_with('₩'), "{worth}");
    let counts = text(&boss, "main", "/stats/stock.count/value");
    assert_eq!(counts, "1건");
    boss.save(FOLDER, "home_boss")?;
    // One click there is enough for what is ready.
    let sale = due(&app, "out", "DC02")?;
    let click = Json::obj(vec![
        ("here", Json::from("home")),
        ("queue", Json::from("stock.out")),
        ("id", Json::from(sale.to_string())),
        ("action", Json::from("complete")),
    ]);
    keeper.act("record.action", click)?;
    assert_eq!(read(&app, sale, "state")?, "done");
    assert_eq!(titles(&keeper, "stock.out", "title").len(), 3);
    sound(&app)
}

#[test]
fn an_arrival_shows_places_when_the_goods_are_there() -> Res<()> {
    let (app, keeper, _) = office()?;
    let mut keeper = Browser::of(&app, keeper)?;
    let is_shown = |keeper: &mut Browser, transfer: i64| -> Res<bool> {
        keeper.visit(&format!("form/stock.transfer/{transfer}"))?;
        Ok(keeper.component("main", "line_ids").is_some())
    };
    let open = field("state").is_in(["ready", "partial"]);
    for (kind, state, expected) in [
        ("in", open.clone(), false),
        ("in", field("state").eq("done"), true),
        ("out", open, true),
    ] {
        let transfer = find(&app, "stock.transfer", field("kind").eq(kind).and(state))?;
        assert_eq!(
            is_shown(&mut keeper, transfer)?,
            expected,
            "{kind} {transfer}"
        );
    }
    Ok(())
}

/// The list says where the goods are, not that they came from "a vendor" or went to "a customer".
#[test]
fn a_movement_names_our_own_place() -> Res<()> {
    let (app, ..) = office()?;
    app.run(&Ctx::system(), |tx| {
        let mut seen = 0;
        for line in tx.search("stock.move.line", field("done").gt(0))? {
            let place = tx.text("stock.move.line", line, "place")?;
            let kind = tx.text("stock.move.line", line, "transfer_id.kind")?;
            assert!(place.contains("창고"), "{place}");
            let between = !matches!(kind.as_str(), "in" | "out");
            assert_eq!(place.contains('→'), between, "{kind} {place}");
            seen += 1;
        }
        assert!(seen > 20, "{seen}");
        Ok(())
    })
}

#[test]
fn who_drives_the_goods_finds_the_address_on_the_paper() -> Res<()> {
    let (app, keeper, _) = office()?;
    let mut browser = Browser::of(&app, keeper)?;
    let known = field("partner_id.street").is_set();
    let mut is_told = |kind: &str| -> Res<bool> {
        let id = find(
            &app,
            "stock.transfer",
            field("kind").eq(kind).and(known.clone()),
        )?;
        let address = read(&app, id, "partner_id.address")?;
        browser.visit(&format!("form/stock.transfer/{id}"))?;
        Ok(browser
            .data("main", "/shown")
            .to_string()
            .contains(&address))
    };
    assert!(is_told("out")?);
    assert!(!is_told("in")?);
    Ok(())
}

#[test]
fn a_count_starts_at_the_stock_of_the_own_warehouse() -> Res<()> {
    let (app, _, boss) = office()?;
    let own = app.run(&Ctx::system(), |tx| {
        let company = tx.link("res.users", boss, "company_id")?;
        let warehouse = app_stock::warehouse::of_company(tx, company.unwrap_or(0))?;
        app_stock::warehouse::stock(tx, warehouse)
    })?;
    let mut boss = Browser::of(&app, boss)?;
    boss.visit("form/stock.count/new")?;
    assert_eq!(
        text(&boss, "main", "/draft/location_id/id"),
        own.to_string()
    );
    Ok(())
}

/// Which columns of a table are not printed, and whether the table is.
fn off_the_paper(browser: &Browser, table: &str) -> (Vec<String>, bool) {
    let is_off = |it: &Json| it.get("screenOnly").and_then(Json::as_bool) == Some(true);
    let frame = browser.component("main", &format!("{table}_frame"));
    let part = browser.component("main", table);
    let columns = part.and_then(|it| it.get("columns")).and_then(Json::as_arr);
    let columns = columns.unwrap_or(&[]).iter().filter(|it| is_off(it));
    let names = columns.map(|it| it.str("field").unwrap().to_string());
    (names.collect(), frame.is_some_and(is_off))
}

/// Our shelves are nothing to the customer, but the numbers of what was delivered are.
#[test]
fn a_delivery_note_has_the_numbers_and_not_the_shelves() -> Res<()> {
    let (app, keeper, _) = office()?;
    let mut browser = Browser::of(&app, keeper)?;
    let mut paper = |kind: &str, has_lot: bool| -> Res<(Vec<String>, bool, bool)> {
        let lots = field("lot_id").is_set();
        let lots = match has_lot {
            true => field("line_ids").any(lots),
            false => field("line_ids").none(lots),
        };
        let done = field("kind").eq(kind).and(field("state").eq("done"));
        let id = find(&app, "stock.transfer", done.and(lots))?;
        browser.visit(&format!("form/stock.transfer/{id}"))?;
        let (columns, is_table_off) = off_the_paper(&browser, "line_ids");
        let places = browser.component("main", "section_places").unwrap();
        let is_off = places.get("screenOnly").and_then(Json::as_bool) == Some(true);
        Ok((columns, is_table_off, is_off))
    };
    let shelf = vec!["source_id".to_string()];
    assert_eq!(paper("out", true)?, (shelf.clone(), false, true));
    assert_eq!(paper("out", false)?, (shelf, true, true));
    assert_eq!(paper("internal", true)?, (Vec::new(), false, false));
    Ok(())
}

#[test]
fn a_transfer_without_goods_is_edited_first() -> Res<()> {
    let (app, keeper, _) = office()?;
    let paper = find(&app, "product.product", field("code").eq("PAP-A4-80"))?;
    let mut browser = Browser::of(&app, keeper)?;
    let mut first = |lines: Vec<Cmd>| -> Res<[bool; 2]> {
        let vals = vals! { "kind" => "out", "move_ids" => lines };
        let id = app.run(&Ctx::system(), |tx| {
            tx.create("stock.transfer", vals.clone())
        })?;
        browser.visit(&format!("form/stock.transfer/{id}"))?;
        Ok(["edit", "run_confirm"].map(|button| {
            let found = browser.component("main", button);
            found.is_some_and(|it| it.str("variant").ok() == Some("primary"))
        }))
    };
    assert_eq!(first(Vec::new())?, [true, false]);
    let line = Cmd::Create(vals! { "product_id" => paper, "quantity" => 2 });
    assert_eq!(first(vec![line])?, [false, true]);
    Ok(())
}
