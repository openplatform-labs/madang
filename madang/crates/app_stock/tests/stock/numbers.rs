//! Lots and serial numbers in the dialogs: a row for each, and the codes that a scanner finds it by.

use crate::setup::{dec, planned, tracked};
use app_stock::complete::{self, Entry, Rest};
use app_stock::transfer::Kind;
use app_stock::{USER, check};
use mbase::{Error, Json, Res};
use mkernel::*;
use mui::App;
use mui::testing::{Browser, user};

const PARTS: &str = "/answers/moves";

fn shop() -> Res<(App, i64)> {
    let app = mui::testing::open(&[app_base::MODULE, app_stock::MODULE])?;
    let keeper = user(&app, "keeper", &[USER])?;
    Ok((app, keeper))
}

fn as_program<T, F: FnOnce(&mut Tx) -> Res<T>>(app: &App, work: F) -> Res<T> {
    app.run(&Ctx::system(), work)
}

/// Goods that came in with these lots.
fn stocked(app: &App, name: &str, tracking: &str, lots: &[(&str, &str)]) -> Res<i64> {
    as_program(app, |tx| {
        let product = tracked(tx, name, tracking)?;
        tx.set("product.product", product, "barcode", format!("88-{name}"))?;
        for (lot, quantity) in lots {
            let transfer = planned(tx, Kind::In, &[(product, *quantity)])?;
            let entry = Entry {
                move_id: tx.links("stock.transfer", transfer, "move_ids")?[0],
                quantity: dec(quantity)?,
                lots: vec![(lot.to_string(), dec(quantity)?)],
            };
            let today = tx.today();
            complete::complete_with(tx, transfer, &[entry], Rest::Later, today)?;
        }
        Ok(product)
    })
}

/// Opens the dialog with the quantities of a transfer.
fn opened<'a>(app: &'a App, keeper: i64, transfer: i64) -> Res<Browser<'a>> {
    let mut browser = Browser::of(app, keeper)?;
    browser.visit(&format!("form/stock.transfer/{transfer}"))?;
    browser.press("main", "run_enter", "action", &[])?;
    Ok(browser)
}

/// Lot, what is there, and the quantity of each row.
fn table(browser: &Browser) -> Vec<String> {
    let rows = browser.data("dialog", PARTS);
    let cell = |row: &Json, name: &str| {
        let cells = row.get("cells");
        let text = cells
            .and_then(|cells| cells.get(name))
            .and_then(Json::as_str);
        text.unwrap_or("").to_string()
    };
    let rows = rows.as_arr().unwrap_or(&[]).iter();
    rows.map(|row| {
        format!(
            "{}|{}|{}",
            cell(row, "lots"),
            cell(row, "there"),
            cell(row, "quantity")
        )
    })
    .collect()
}

fn codes(browser: &Browser, row: usize) -> String {
    let codes = browser.data("dialog", &format!("{PARTS}/{row}/codes"));
    codes.to_string()
}

fn write(browser: &mut Browser, row: usize, cell: &str, text: &str) {
    let path = format!("{PARTS}/{row}/cells/{cell}");
    browser.put("dialog", &path, Json::from(text));
}

fn finish(browser: &mut Browser) -> Res<String> {
    browser.press("dialog", "run_complete", "action", &[])?;
    let shown = browser.data("dialog", "/errors").to_string();
    let notice = browser.data("dialog", "/notice").to_string();
    if browser.has("dialog") {
        return Ok(format!("{notice}{shown}"));
    }
    Ok(String::new())
}

/// The lots that went, with their quantities.
fn went(app: &App, transfer: i64) -> Res<Vec<String>> {
    let found = as_program(app, |tx| {
        let mut found = Vec::new();
        for line in tx.links("stock.transfer", transfer, "line_ids")? {
            let done = tx.dec("stock.move.line", line, "done")?;
            let lot = tx.text("stock.move.line", line, "lot_id.name")?;
            found.push(format!("{lot} {done}"));
        }
        found.sort();
        Ok(found)
    })?;
    as_program(app, check::invariants)?;
    Ok(found)
}

#[test]
fn every_lot_that_lies_there_has_a_row() -> Res<()> {
    let (app, keeper) = shop()?;
    let ink = stocked(
        &app,
        "잉크",
        "lot",
        &[("가", "4"), ("나", "6"), ("다", "5")],
    )?;
    let sale = as_program(&app, |tx| planned(tx, Kind::Out, &[(ink, "5")]))?;
    let mut browser = opened(&app, keeper, sale)?;
    assert_eq!(
        table(&browser),
        ["가|4|4", "나|6|1", "다|5|"],
        "what is set aside, then the others"
    );
    // The barcode of the goods leads to a lot that is set aside, the number of a lot to its row.
    assert!(codes(&browser, 0).starts_with("[\"가\",\"88-잉크\""));
    assert_eq!(codes(&browser, 2), "[\"다\"]");
    let locked = browser.data("dialog", &format!("{PARTS}/0/readonly"));
    assert_eq!(locked.to_string(), "[\"lots\"]", "nobody mistypes it");
    write(&mut browser, 0, "quantity", "");
    write(&mut browser, 1, "quantity", "2");
    write(&mut browser, 2, "quantity", "3");
    assert_eq!(finish(&mut browser)?, "");
    assert_eq!(went(&app, sale)?, ["나 2", "다 3"]);
    Ok(())
}

#[test]
fn of_many_lots_the_others_are_named() -> Res<()> {
    let (app, keeper) = shop()?;
    let names: Vec<String> = (1..16).map(|number| format!("P{number:02}")).collect();
    let pieces: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "1")).collect();
    let printer = stocked(&app, "프린터", "serial", &pieces)?;
    let sale = as_program(&app, |tx| planned(tx, Kind::Out, &[(printer, "2")]))?;
    let mut browser = opened(&app, keeper, sale)?;
    let rows = table(&browser);
    assert_eq!((rows.len(), rows[0].as_str()), (13, "P01|1|1"));
    assert_eq!(rows[12], "||", "for a number that isn't listed");
    let single = browser.data("dialog", &format!("{PARTS}/1/single"));
    assert_eq!(single.as_bool(), Some(true));
    write(&mut browser, 0, "quantity", "0");
    write(&mut browser, 12, "lots", "P99");
    write(&mut browser, 12, "quantity", "1");
    assert!(finish(&mut browser)?.contains("'P99' 번호가 없습니다"));
    write(&mut browser, 12, "lots", "P15");
    assert_eq!(finish(&mut browser)?, "");
    assert_eq!(went(&app, sale)?, ["P02 1", "P15 1"]);
    Ok(())
}

#[test]
fn goods_that_arrive_in_two_lots_are_split() -> Res<()> {
    let (app, keeper) = shop()?;
    let (ink, tape) = as_program(&app, |tx| {
        let ink = tracked(tx, "잉크", "lot")?;
        Ok((ink, tracked(tx, "테이프", "none")?))
    })?;
    let arrival = as_program(&app, |tx| {
        planned(tx, Kind::In, &[(ink, "50"), (tape, "3")])
    })?;
    let mut browser = opened(&app, keeper, arrival)?;
    assert_eq!(table(&browser), ["||50", "||3"]);
    let rows = browser.data("dialog", PARTS).as_arr().unwrap().to_vec();
    assert_eq!(rows[1].get("fixed").and_then(Json::as_bool), Some(true));
    let first = rows[0].str("id")?;
    let second = Json::parse(&format!(
        r#"{{"id":"new_1","of":"{first}","cells":{{"product":"","lots":"L2","quantity":"20"}}}}"#
    ))?;
    browser.put(
        "dialog",
        PARTS,
        Json::Arr(vec![rows[0].clone(), second, rows[1].clone()]),
    );
    assert!(finish(&mut browser)?.contains("'잉크'의 로트·일련번호를 적으십시오."));
    write(&mut browser, 0, "lots", "L1");
    write(&mut browser, 0, "quantity", "30");
    assert_eq!(finish(&mut browser)?, "");
    assert_eq!(went(&app, arrival)?, [" 3", "L1 30", "L2 20"]);
    Ok(())
}

#[test]
fn every_piece_with_a_serial_number_has_a_row() -> Res<()> {
    let (app, keeper) = shop()?;
    let printer = as_program(&app, |tx| tracked(tx, "프린터", "serial"))?;
    let arrival = as_program(&app, |tx| planned(tx, Kind::In, &[(printer, "3")]))?;
    let mut browser = opened(&app, keeper, arrival)?;
    assert_eq!(table(&browser), ["||1", "||1", "||1"]);
    let title = browser.data("dialog", &format!("{PARTS}/1/cells/product"));
    assert!(title.as_str().unwrap().contains("중 2번째"), "{title}");
    let fixed = browser.data("dialog", &format!("{PARTS}/1/fixed"));
    assert_eq!(fixed.as_bool(), Some(true), "one piece isn't two");
    assert!(finish(&mut browser)?.contains("'프린터'의 로트·일련번호를 적으십시오."));
    // The third one didn't come.
    write(&mut browser, 0, "lots", "S1");
    write(&mut browser, 1, "lots", "S2");
    assert_eq!(finish(&mut browser)?, "");
    assert_eq!(went(&app, arrival)?, ["S1 1", "S2 1"]);
    let rest = field("backorder_of_id").eq(arrival);
    let rest = as_program(&app, |tx| tx.find("stock.transfer", rest))?;
    let rest = rest.ok_or_else(|| Error::Bug("nothing is left".to_string()))?;
    // A list out of a mail goes into one row.
    let more = as_program(&app, |tx| planned(tx, Kind::In, &[(printer, "2")]))?;
    let mut browser = opened(&app, keeper, more)?;
    write(&mut browser, 0, "lots", "S4, S5");
    assert_eq!(finish(&mut browser)?, "");
    assert_eq!(went(&app, more)?, ["S4 1", "S5 1"]);
    let mut browser = opened(&app, keeper, rest)?;
    assert_eq!(table(&browser), ["||1"]);
    write(&mut browser, 0, "lots", "S1");
    assert!(
        !finish(&mut browser)?.is_empty(),
        "this one is here already"
    );
    Ok(())
}
