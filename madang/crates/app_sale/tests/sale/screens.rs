//! The work of a seller on the screens.

use crate::hands::*;
use crate::setup::*;
use app_account::entry;
use app_sale::order;
use mbase::{Json, Res};
use mkernel::*;
use mui::testing::Browser;

const LINE: &str = "sale.order.line";

struct Desk {
    office: Office,
    customer: i64,
    boxes: i64,
    help: i64,
}

fn desk() -> Res<Desk> {
    let office = Office::new()?;
    let (customer, boxes, help) = office.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let boxes = goods(tx, "포장 상자", "1200", 30)?;
        Ok((customer, boxes, service(tx, "설치", "50000")?))
    })?;
    Ok(Desk {
        office,
        customer,
        boxes,
        help,
    })
}

/// Writes a quotation over ten boxes and an hour of help on the form, and saves it.
fn write(browser: &mut Browser, desk: &Desk) -> Res<i64> {
    browser.visit("list/sale.quote")?;
    click(browser, "new")?;
    fill(browser, "partner_id", record(desk.customer))?;
    for (row, product, quantity) in [(0, desk.boxes, "10"), (1, desk.help, "1")] {
        add_line(browser)?;
        fill_cell(browser, row, "product_id", record(product))?;
        fill_cell(browser, row, "quantity", Json::from(quantity))?;
    }
    let cell = |name: &str| format!("/draft/line_ids/0/cells/{name}");
    assert_eq!(words(browser, "main", &cell("unit_price")), "1200");
    assert_eq!(words(browser, "main", &cell("untaxed")), "12000");
    assert_eq!(words(browser, "main", &cell("name")), "");
    click(browser, "save")?;
    let place = browser.location();
    let id = place
        .split('?')
        .next()
        .and_then(|place| place.rsplit('/').next());
    Ok(id.and_then(|id| id.parse().ok()).unwrap())
}

#[test]
fn a_quotation_is_written_confirmed_and_invoiced() -> Res<()> {
    let desk = desk()?;
    let mut browser = desk.office.browser(desk.office.people.ann)?;
    let id = write(&mut browser, &desk)?;
    let form = format!("form/sale.order/{id}");
    assert!(
        browser.location().starts_with(&form),
        "{}",
        browser.location()
    );
    browser.save(OUT, "sale_form_quote")?;
    click(&mut browser, "run_send")?;
    click(&mut browser, "run_confirm")?;
    assert!(!browser.has("dialog"), "there is nothing to ask");
    browser.save(OUT, "sale_form_order")?;

    click(&mut browser, "run_deposit")?;
    browser.save(OUT, "sale_dialog_deposit")?;
    answer(&mut browser, "percent", Json::from("30"));
    submit(&mut browser, "deposit")?;
    browser.visit(&form)?;
    assert_eq!(count(&browser, "/lines/deposit_ids"), 1);

    click(&mut browser, "run_invoice_some")?;
    let first = words(&browser, "dialog", "/answers/lines/0/cells/product");
    assert_eq!(first, "설치 (남은 1 개)");
    assert_eq!(
        browser.data("dialog", "/answers/takes_deposits"),
        Json::Bool(false)
    );
    browser.save(OUT, "sale_dialog_some")?;
    submit(&mut browser, "invoice_some")?;
    let made = desk.office.system(|tx| {
        // The help and the down payment together would be more than the order.
        assert_eq!(standing(tx, id)?, four("waiting", "waiting", "68200", "0"));
        tx.count(entry::MODEL, field("sale_order_ids").eq(id))
    })?;
    assert_eq!(made, 2);
    browser.visit(&form)?;
    browser.save(OUT, "sale_form_running")?;
    desk.office.system(check)
}

#[test]
fn an_old_quotation_from_a_chance_asks_twice_in_one_dialog() -> Res<()> {
    let desk = desk()?;
    let mut browser = desk.office.browser(desk.office.people.ann)?;
    let id = write(&mut browser, &desk)?;
    let chance = desk.office.as_user(desk.office.people.ann, |tx| {
        let chance = vals! { "name" => "사무실 이전", "partner_id" => desk.customer };
        let chance = tx.create("crm.lead", chance)?;
        let vals = vals! {
            "lead_id" => chance,
            "date" => day("2026-10-01"),
            "valid_until" => day("2026-10-31"),
        };
        tx.write(order::MODEL, &[id], vals)?;
        Ok(chance)
    })?;
    browser.visit(&format!("form/sale.order/{id}"))?;
    browser.save(OUT, "sale_form_late")?;
    click(&mut browser, "run_confirm")?;
    assert!(browser.has("dialog"));
    assert_eq!(browser.data("dialog", "/answers/win"), Json::Bool(true));
    browser.save(OUT, "sale_dialog_confirm")?;
    submit(&mut browser, "confirm")?;
    assert!(!browser.has("dialog"));
    desk.office.system(|tx| {
        assert_eq!(tx.text(order::MODEL, id, "state")?, "confirmed");
        assert_eq!(tx.text("crm.lead", chance, "state")?, "won");
        Ok(())
    })
}

#[test]
fn what_is_typed_beside_the_price_list_is_saved_as_it_was_shown() -> Res<()> {
    let desk = desk()?;
    let mut browser = desk.office.browser(desk.office.people.ann)?;
    let id = write(&mut browser, &desk)?;
    click(&mut browser, "edit")?;
    fill_cell(&mut browser, 0, "discount", Json::from("5"))?;
    add_line(&mut browser)?;
    fill_cell(&mut browser, 2, "product_id", record(desk.boxes))?;
    fill_cell(&mut browser, 2, "discount", Json::from("10"))?;
    fill_cell(&mut browser, 2, "quantity", Json::from("4"))?;
    add_line(&mut browser)?;
    fill_cell(&mut browser, 3, "product_id", record(desk.help))?;
    fill_cell(&mut browser, 3, "unit_price", Json::from("45000"))?;
    // Another product has the price of the list again.
    add_line(&mut browser)?;
    fill_cell(&mut browser, 4, "product_id", record(desk.help))?;
    fill_cell(&mut browser, 4, "unit_price", Json::from("1"))?;
    fill_cell(&mut browser, 4, "product_id", record(desk.boxes))?;
    let wanted = [
        ("1200", "5", "11400"),
        ("50000", "0", "50000"),
        ("1200", "10", "4320"),
        ("45000", "0", "45000"),
        ("1200", "0", "1200"),
    ];
    for (row, (price, discount, untaxed)) in wanted.iter().enumerate() {
        let cell = |name: &str| {
            let path = format!("/draft/line_ids/{row}/cells/{name}");
            words(&browser, "main", &path)
        };
        assert_eq!(cell("unit_price"), *price, "{row}");
        assert_eq!(cell("discount"), *discount, "{row}");
        assert_eq!(cell("untaxed"), *untaxed, "{row}");
    }
    click(&mut browser, "save")?;
    desk.office.system(|tx| {
        for (row, (price, discount, untaxed)) in wanted.iter().enumerate() {
            let own = line_of(tx, id, row)?;
            assert_eq!(tx.dec(LINE, own, "unit_price")?, dec(price), "{row}");
            assert_eq!(tx.dec(LINE, own, "discount")?, dec(discount), "{row}");
            assert_eq!(tx.dec(LINE, own, "untaxed")?, dec(untaxed), "{row}");
        }
        // It stays when the quantity changes later.
        let own = line_of(tx, id, 2)?;
        tx.set(LINE, own, "quantity", 40)?;
        assert_eq!(tx.dec(LINE, own, "discount")?, dec("10"));
        check(tx)
    })
}

#[test]
fn a_refused_quantity_stays_on_the_form_with_the_reason() -> Res<()> {
    let desk = desk()?;
    let ann = desk.office.people.ann;
    let id = desk
        .office
        .as_user(ann, |tx| sell(tx, desk.customer, &[(desk.boxes, 10)]))?;
    desk.office.system(|tx| ship(tx, id, &[6]))?;
    let mut browser = desk.office.browser(ann)?;
    browser.visit(&format!("form/sale.order/{id}"))?;
    click(&mut browser, "edit")?;
    fill_cell(&mut browser, 0, "quantity", Json::from("4"))?;
    click(&mut browser, "save")?;
    let notice = words(&browser, "main", "/notice");
    assert!(notice.contains("이미 6을(를) 보냈습니다"), "{notice}");
    let typed = words(&browser, "main", "/draft/line_ids/0/cells/quantity");
    assert_eq!(typed, "4");
    fill_cell(&mut browser, 0, "quantity", Json::from("7"))?;
    click(&mut browser, "save")?;
    desk.office.system(|tx| {
        let own = line_of(tx, id, 0)?;
        assert_eq!(tx.dec(LINE, own, "planned")?, dec("1"));
        check(tx)
    })
}

#[test]
fn the_other_papers_show_where_they_come_from() -> Res<()> {
    let desk = desk()?;
    let people = desk.office.people;
    let id = desk.office.as_user(people.ann, |tx| {
        let id = sell(tx, desk.customer, &[(desk.boxes, 10), (desk.help, 1)])?;
        press(tx, id, "invoice")?;
        Ok(id)
    })?;
    let (out, made) = desk.office.system(|tx| {
        let made = tx.find(entry::MODEL, field("sale_order_ids").eq(id))?;
        Ok((open_deliveries(tx, id)?[0], made.unwrap()))
    })?;
    let shown = |browser: &Browser| browser.session().contains("S2612-00001");
    for (user, place, name) in [
        (
            people.all,
            format!("form/res.partner/{}", desk.customer),
            "partner",
        ),
        (
            people.all,
            format!("form/product.product/{}", desk.boxes),
            "product",
        ),
        (people.ann, format!("form/stock.transfer/{out}"), "transfer"),
        (
            people.keeper,
            format!("form/stock.transfer/{out}"),
            "transfer_keeper",
        ),
        (people.clerk, format!("form/account.move/{made}"), "invoice"),
    ] {
        let mut browser = desk.office.browser(user)?;
        browser.visit(&place)?;
        assert!(browser.location().starts_with(&place), "{place}");
        browser.save(OUT, &format!("sale_from_{name}"))?;
        assert_eq!(shown(&browser), name != "product", "{name}");
    }
    let mut browser = desk.office.browser(people.ann)?;
    browser.visit(&format!("form/product.product/{}", desk.boxes))?;
    browser.press("main", "related", "onOpen", &[("id", "sales")])?;
    assert_eq!(count(&browser, "/rows"), 1);
    Ok(())
}

#[test]
fn every_document_of_a_sale_shows_the_same_way() -> Res<()> {
    let desk = desk()?;
    let ann = desk.office.people.ann;
    let chance = desk.office.as_user(ann, |tx| {
        let vals = vals! { "name" => "사무실 이전", "partner_id" => desk.customer };
        tx.create("crm.lead", vals)
    })?;
    let id = desk.office.as_user(ann, |tx| {
        let id = quote(tx, desk.customer, &[(desk.boxes, 10)])?;
        tx.set(order::MODEL, id, "lead_id", chance)?;
        order::confirm(tx, id)?;
        Ok(id)
    })?;
    let (out, invoice) = desk.office.system(|tx| {
        ship(tx, id, &[10])?;
        let out = tx.links(order::MODEL, id, "transfer_ids")?[0];
        Ok((out, bill(tx, id)?))
    })?;
    let places = [
        format!("form/crm.lead/{chance}"),
        format!("form/sale.order/{id}"),
        format!("form/stock.transfer/{out}"),
        format!("form/account.move/{invoice}"),
    ];
    let mut browser = desk.office.browser(ann)?;
    for (own, place) in places.iter().enumerate() {
        browser.visit(place)?;
        let titles: Vec<String> = (0..5)
            .map(|step| words(&browser, "main", &format!("/flow/{step}/label")))
            .collect();
        // Payments are for the accountants.
        assert_eq!(titles.join(" ").trim(), "기회 주문 출고 청구", "{place}");
        for step in 0..4 {
            let docs = format!("/flow/{step}/docs");
            assert_eq!(count(&browser, &docs), 1, "{place} {step}");
            let here = browser.data("main", &format!("{docs}/0/current"));
            assert_eq!(here.as_bool() == Some(true), step == own, "{place} {step}");
        }
        assert_eq!(words(&browser, "main", "/flow/2/status"), "done");
    }
    Ok(())
}

/// Whoever only sells to us has no orders, and nobody asks for their terms.
#[test]
fn a_vendor_is_not_shown_as_a_customer() -> Res<()> {
    let office = Office::new()?;
    let shop = office.system(|tx| partner(tx, "모의상사"))?;
    let mut browser = office.browser(office.people.all)?;
    let mut has_orders = |vals: Vals| -> Res<[bool; 3]> {
        office.system(|tx| tx.write("res.partner", &[shop], vals))?;
        browser.visit(&format!("form/res.partner/{shop}"))?;
        let shown = ["order_ids", "bought", "run_quote"];
        Ok(shown.map(|name| browser.component("main", name).is_some()))
    };
    let neither = vals! { "is_customer" => false, "is_vendor" => false };
    assert_eq!(has_orders(neither)?, [true; 3]);
    assert_eq!(has_orders(vals! { "is_vendor" => true })?, [false; 3]);
    assert_eq!(has_orders(vals! { "is_customer" => true })?, [true; 3]);
    Ok(())
}

/// A quotation from the page of a customer has no lines yet, so there is nothing to send.
#[test]
fn a_quotation_is_filled_before_it_is_sent() -> Res<()> {
    let desk = desk()?;
    let ann = desk.office.people.ann;
    let (empty, full) = desk.office.as_user(ann, |tx| {
        let empty = tx.create(order::MODEL, vals! { "partner_id" => desk.customer })?;
        Ok((empty, quote(tx, desk.customer, &[(desk.boxes, 1)])?))
    })?;
    let mut browser = desk.office.browser(ann)?;
    let mut first = |id: i64| -> Res<String> {
        browser.visit(&format!("form/sale.order/{id}"))?;
        let header = browser.component("main", "header");
        Ok(header
            .and_then(|it| it.str("primary").ok())
            .unwrap_or_default()
            .to_string())
    };
    assert_eq!(first(empty)?, "edit");
    assert_eq!(first(full)?, "run_send");
    Ok(())
}

/// Three of ten boxes came back after they were invoiced, so this order waits for a refund and not for an invoice.
#[test]
fn an_order_to_refund_is_no_order_to_invoice() -> Res<()> {
    let desk = desk()?;
    let ann = desk.office.people.ann;
    let (refund, due) = desk.office.as_user(ann, |tx| {
        let mut made = Vec::new();
        for _ in 0..2 {
            let id = sell(tx, desk.customer, &[(desk.boxes, 10)])?;
            tx.sudo(|tx| ship(tx, id, &[10]))?;
            made.push(id);
        }
        tx.sudo(|tx| {
            bill(tx, made[0])?;
            let line = line_of(tx, made[0], 0)?;
            bring_back(tx, line, 3)
        })?;
        Ok((made[0], made[1]))
    })?;
    let mut browser = desk.office.browser(ann)?;
    browser.visit("home")?;
    let work = browser.data("main", "/queues/sale.due/items");
    let work = work.as_arr().unwrap_or(&[]).to_vec();
    let waiting: Vec<&str> = work
        .iter()
        .filter_map(|it| it.get("id")?.as_str())
        .collect();
    assert_eq!(waiting, [due.to_string().as_str()]);
    assert_eq!(words(&browser, "main", "/stats/sale.refund/value"), "1건");
    browser.visit(&words(&browser, "main", "/stats/sale.refund/location"))?;
    assert_eq!(words(&browser, "main", "/rows/0/id"), refund.to_string());
    desk.office.system(check)
}

/// The button asks how much of a contract is due, and the order then shows both sums.
#[test]
fn a_part_of_a_contract_is_invoiced() -> Res<()> {
    let desk = desk()?;
    let id = desk.office.system(|tx| {
        tx.set("product.product", desk.help, "invoice_rule", "amount")?;
        tx.set("product.product", desk.help, "list_price", dec("80000000"))?;
        sell(tx, desk.customer, &[(desk.help, 1), (desk.boxes, 2)])
    })?;
    let mut browser = desk.office.browser(desk.office.people.ann)?;
    let form = format!("form/sale.order/{id}");
    browser.visit(&form)?;
    click(&mut browser, "run_invoice")?;
    let first = words(&browser, "dialog", "/answers/lines/0/cells/product");
    assert_eq!(first, "설치 (남은 80,000,000)");
    let path = "/answers/lines/0/cells/amount";
    assert_eq!(words(&browser, "dialog", path), "80000000");
    browser.save(OUT, "sale_dialog_amount")?;
    browser.put("dialog", path, Json::from("44000000"));
    submit(&mut browser, "invoice_some")?;
    let own = desk.office.system(|tx| {
        let own = line_of(tx, id, 0)?;
        assert_eq!(tx.dec(LINE, own, "open_amount")?, dec("36000000"));
        Ok(own)
    })?;
    browser.visit(&form)?;
    let shown = browser.data("main", "").to_string();
    assert!(shown.contains("36000000"), "{shown}");
    browser.save(OUT, "sale_form_amount")?;
    browser.visit(&format!("form/{LINE}/{own}"))?;
    browser.save(OUT, "sale_line_amount")?;
    desk.office.system(check)
}
