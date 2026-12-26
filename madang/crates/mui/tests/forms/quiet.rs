//! What says nothing doesn't show.

use crate::deal::{MODULE, Office};
use crate::hands::{Hands, record};
use mbase::{Dec, Json, Res};
use mkernel::field;
use mui::place::{FormPlace, Place};
use mui::testing::Browser;
use mui::{Item, LineField, Lines, Module, Screens, Section, Totals};

/// Delivered goods and what is due show only once there are some.
const QUIET: Module = Module {
    models: |_| Ok(()),
    screens: |s: &mut Screens| {
        s.change_form("deal.order", |form| {
            form.change_section("main", |mut main| {
                main.items.retain(|item| item.path != "boxes");
                main.item(Item::new("boxes").hide_zero())
            })
            .change_lines("line_ids", |mut lines| {
                lines.columns.retain(|column| column.path != "done");
                lines.columns.retain(|column| column.path != "qty");
                lines
                    .after("price")
                    .column(LineField::new("done").readonly().hide_zero())
                    .column(
                        LineField::new("qty")
                            .when(field("is_rush").eq(false))
                            .when_read(field("boxes").lt(100)),
                    )
            })
            .change_totals(|_| {
                Totals::new().total("합계", "total").due_when(
                    "받을 돈",
                    "total",
                    field("is_rush").eq(true),
                )
            })
        });
        s.change_list("deal.order", |list| list.new_button("새 주문서"));
    },
    admin: mui::no_screens,
};

fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

fn heads(browser: &Browser) -> Vec<String> {
    let table = browser.component("main", "line_ids").unwrap();
    let columns = table.get("columns").unwrap().as_arr().unwrap().iter();
    columns
        .map(|column| column.str("field").unwrap().to_string())
        .collect()
}

fn sums(browser: &Browser) -> Vec<String> {
    let sums = browser.data("main", "/sums");
    let rows = sums.as_arr().unwrap().iter();
    rows.map(|row| row.str("label").unwrap().to_string())
        .collect()
}

#[test]
fn a_column_without_a_word_is_left_out() -> Res<()> {
    let office = Office::with(&[MODULE, QUIET])?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    // No line has a product, a day or anything delivered.
    assert_eq!(heads(&browser), ["name", "price", "qty", "amount"]);
    browser.press_button("edit")?;
    let inputs = ["product_id", "name", "price", "qty", "day", "amount"];
    assert_eq!(heads(&browser), inputs);
    // An input keeps its zero.
    browser.write_cell(0, "price", "0")?;
    assert_eq!(browser.cell(0, "price"), "0");
    browser.fill_cell(1, "product_id", record(office.drill, "드릴"))?;
    browser.press_button("save")?;
    let told = ["product_id", "name", "price", "qty", "amount"];
    assert_eq!(heads(&browser), told);

    office.meanwhile(|tx| tx.set("deal.line", 1, "done", 1))?;
    let mut browser = office.editing()?;
    assert!(heads(&browser).contains(&"done".to_string()));
    assert_eq!(browser.cell(0, "done"), "1");
    assert_eq!(browser.cell(1, "done"), "");
    browser.press_button("save")?;
    assert!(heads(&browser).contains(&"done".to_string()));
    browser.save(env!("CARGO_TARGET_TMPDIR"), "form_quiet")
}

#[test]
fn a_long_number_is_short_to_read_and_whole_to_edit() -> Res<()> {
    let rounded = Module {
        models: |b| {
            b.extend("deal.line")
                .change("price", |price| price.shown_digits(1))
                .done()
        },
        screens: |_| {},
        admin: mui::no_screens,
    };
    let office = Office::with(&[MODULE, rounded])?;
    office.meanwhile(|tx| tx.set("deal.line", 1, "price", dec("7.25")))?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    assert_eq!(browser.text("/lines/line_ids/0/cells/price"), "7.3");
    browser.press_button("edit")?;
    assert_eq!(browser.cell(0, "price"), "7.25");
    Ok(())
}

#[test]
fn a_column_that_shows_only_for_some_documents() -> Res<()> {
    let office = Office::with(&[MODULE, QUIET])?;
    let mut browser = office.editing()?;
    let has_quantity = |browser: &Browser| heads(browser).contains(&"qty".to_string());
    assert!(has_quantity(&browser));
    browser.fill("is_rush", Json::Bool(true))?;
    assert!(!has_quantity(&browser));
    browser.write("reason", "행사")?;
    browser.write_cell(0, "price", "7")?;
    browser.press_button("save")?;
    assert!(!has_quantity(&browser));
    // What doesn't show is as it was.
    let quantity = office.meanwhile(|tx| tx.dec("deal.line", 2, "qty"))?;
    assert_eq!(quantity.to_string(), "100");
    Ok(())
}

#[test]
fn a_column_only_to_write_is_gone_when_reading() -> Res<()> {
    let office = Office::with(&[MODULE, QUIET])?;
    let mut browser = office.editing()?;
    let has_quantity = |browser: &Browser| heads(browser).contains(&"qty".to_string());
    browser.write("boxes", "100")?;
    assert!(has_quantity(&browser), "it can still be filled in");
    browser.press_button("save")?;
    assert!(!has_quantity(&browser));
    Ok(())
}

#[test]
fn a_form_has_other_sums_below_other_lines() -> Res<()> {
    let more = Module {
        models: |_| Ok(()),
        screens: |s: &mut Screens| {
            s.change_form("deal.order", |form| {
                form.totals(Totals::named("again").row("다시", "total"))
            });
        },
        admin: mui::no_screens,
    };
    let office = Office::with(&[MODULE, more])?;
    let mut browser = office.editing()?;
    let again = "/sums_again/0/value";
    assert_eq!(browser.text(again), browser.text("/sums/0/value"));
    browser.write_cell(0, "price", "7")?;
    assert_eq!(browser.text(again), browser.text("/sums/0/value"));
    browser.press_button("save")?;
    assert_eq!(browser.text(again), browser.text("/sums/0/value"));
    assert_eq!(browser.component_type("again"), "Totals");
    Ok(())
}

#[test]
fn an_order_without_lines_keeps_its_table() -> Res<()> {
    let office = Office::with(&[MODULE, QUIET])?;
    office.meanwhile(|tx| tx.delete("deal.line", &[1, 2]))?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    assert!(heads(&browser).contains(&"day".to_string()));
    Ok(())
}

#[test]
fn a_sum_that_nobody_owes_yet_is_left_out() -> Res<()> {
    let office = Office::with(&[MODULE, QUIET])?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    assert_eq!(sums(&browser), ["합계"]);
    browser.press_button("edit")?;
    assert_eq!(sums(&browser), ["합계"]);
    browser.fill("is_rush", Json::Bool(true))?;
    assert_eq!(sums(&browser), ["합계", "받을 돈"]);
    browser.write("reason", "행사")?;
    browser.press_button("save")?;
    assert_eq!(sums(&browser), ["합계", "받을 돈"]);
    Ok(())
}

#[test]
fn a_new_document_is_called_what_the_button_says() -> Res<()> {
    let office = Office::with(&[MODULE, QUIET])?;
    let mut browser = office.browser()?;
    for (list, title) in [
        ("deal.order", "새 주문서"),
        ("deal.rush", "새 주문"),
        ("", "새 주문"),
    ] {
        browser.go(&Place::Form(FormPlace {
            model: "deal.order".to_string(),
            id: None,
            list: list.to_string(),
        }))?;
        assert_eq!(browser.text("/title"), title, "{list}");
    }
    Ok(())
}

#[test]
fn what_nobody_can_fill_in_waits_until_there_is_something_in_it() -> Res<()> {
    const RESULTS: Module = Module {
        models: |_| Ok(()),
        screens: |s: &mut Screens| {
            s.change_form("deal.order", |form| {
                form.section(Section::new("sum", "금액").item(Item::new("total").readonly()))
                    .lines(
                        Lines::new("delivery_ids", "출고")
                            .columns(&["name"])
                            .readonly(),
                    )
            });
        },
        admin: mui::no_screens,
    };
    let office = Office::with(&[MODULE, RESULTS])?;
    // What is hidden keeps its place as a notice without words.
    let shown = |browser: &Browser| {
        ["section_sum", "total", "delivery_ids_frame"].map(|name| {
            let part = browser.component("main", name).unwrap();
            part.str("component").unwrap() != "Notice"
        })
    };
    let mut browser = office.starting()?;
    assert_eq!(shown(&browser), [false, false, false]);
    browser.add_line("new_a_1", "item")?;
    browser.write_cell(0, "price", "300")?;
    assert_eq!(shown(&browser), [true, true, false]);
    let mut browser = office.editing()?;
    assert_eq!(shown(&browser), [true, true, true]);
    // An order that has been saved can have a sum of nothing.
    browser.fill("discount", Json::from("100"))?;
    assert_eq!(shown(&browser), [true, true, true]);
    Ok(())
}

#[test]
fn a_zero_that_says_nothing_counts_as_empty() -> Res<()> {
    let office = Office::with(&[MODULE, QUIET])?;
    let is_empty = |browser: &Browser| {
        let line = browser.component("main", "empty").unwrap().str("text");
        line.unwrap().contains("상자")
    };
    office.meanwhile(|tx| tx.set("deal.order", office.order, "boxes", 0))?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    assert!(browser.component("main", "boxes").is_none());
    assert!(is_empty(&browser));
    // Somebody who edits sees the zero and can change it.
    browser.press_button("edit")?;
    assert_eq!(browser.data("main", "/draft/boxes").as_str(), Some("0"));
    office.meanwhile(|tx| tx.set("deal.order", office.order, "boxes", 3))?;
    let mut browser = office.browser()?;
    browser.go(&Place::form("deal.order", Some(office.order)))?;
    assert!(browser.component("main", "boxes").is_some());
    assert!(!is_empty(&browser));
    Ok(())
}
