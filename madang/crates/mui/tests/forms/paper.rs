//! What a module says about the printed page of its documents.

use crate::deal::{MODULE, Office};
use mbase::{Json, Res};
use mkernel::*;
use mui::place::Place;
use mui::{FormView, Item, LineField, Lines, Module, Screens, Section, Step};

/// For the customer: without our cost, and the lines only while it is a draft.
const PAPER: Module = Module {
    models: |b: &mut Builder| b.extend("deal.order").field("shelf", text("선반")).done(),
    screens: |s: &mut Screens| {
        s.letterhead(|tx| {
            let user = tx.uid();
            Ok(format!("전화 02-000-0000\n담당 {user}"))
        });
        s.change_form("deal.order", |_| {
            FormView::new("deal.order")
                .step(Step::this("order", "주문"))
                .step(Step::new("delivery", "출고", "delivery_ids"))
                .section(
                    Section::new("main", "주문")
                        .item(Item::new("title"))
                        .item(Item::new("partner_id").internal())
                        .item(Item::new("shelf")),
                )
                .lines(
                    Lines::new("line_ids", "품목")
                        .internal_when(field("state").ne("draft"))
                        .column(LineField::new("name"))
                        .column(LineField::new("qty").internal())
                        .column(LineField::new("price").internal_when(field("state").eq("open"))),
                )
                .section(
                    Section::new("inner", "안에서 보는 것")
                        .internal()
                        .fields(&["name"]),
                )
                .section(
                    Section::new("early", "처음에만 안에서 보는 것")
                        .internal_when(field("state").eq("draft"))
                        .fields(&["date"]),
                )
        });
    },
    admin: mui::no_screens,
};

#[test]
fn what_is_internal_stays_off_the_paper() -> Res<()> {
    let office = Office::with(&[MODULE, PAPER])?;
    let mut browser = office.browser()?;
    let mut kept = |state: &str| -> Res<Vec<bool>> {
        office.meanwhile(|tx| tx.set("deal.order", office.order, "state", state))?;
        browser.go(&Place::form("deal.order", Some(office.order)))?;
        let is_kept = |id: &str| {
            let component = browser.component("main", id).unwrap();
            component.get("screenOnly") == Some(&Json::from(true))
        };
        let names = [
            "section_main",
            "partner_id",
            "line_ids_frame",
            "section_inner",
            "section_early",
        ];
        let mut found: Vec<bool> = names.iter().map(|id| is_kept(id)).collect();
        // The line that names the empty fields.
        found.push(is_kept("empty_frame"));
        let columns = browser
            .component("main", "line_ids")
            .unwrap()
            .get("columns");
        for column in columns.unwrap().as_arr().unwrap() {
            found.push(column.get("screenOnly") == Some(&Json::from(true)));
        }
        Ok(found)
    };
    assert_eq!(
        kept("draft")?,
        [false, true, false, true, true, true, false, true, false]
    );
    assert_eq!(
        kept("open")?,
        [false, true, true, true, false, true, false, true, true]
    );
    Ok(())
}

#[test]
fn the_letterhead_is_that_of_the_company() -> Res<()> {
    let office = Office::with(&[MODULE, PAPER])?;
    let mut browser = office.browser()?;
    let said = format!("전화 02-000-0000\n담당 {}", office.clerk);
    assert_eq!(
        browser.data("shell", "/letterhead").as_str(),
        Some(said.as_str())
    );
    // It follows with the next screen after somebody has changed it.
    browser.put("shell", "/letterhead", Json::from(""));
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    assert_eq!(
        browser.data("shell", "/letterhead").as_str(),
        Some(said.as_str())
    );
    Ok(())
}
