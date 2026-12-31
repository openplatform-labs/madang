//! The screens with the program and its demo behind them.

use crate::shared::dec;
use mbase::{Json, Res};
use mkernel::*;
use mui::App;
use mui::testing::{Browser, user};

fn office() -> Res<App> {
    let app = mui::testing::open(&[
        app_base::MODULE,
        app_stock::MODULE,
        app_account::MODULE,
        app_purchase::MODULE,
    ])?;
    app.run(&Ctx::system(), app_purchase::demo::load)?;
    Ok(app)
}

const FOLDER: &str = env!("CARGO_TARGET_TMPDIR");

fn text(browser: &Browser, surface: &str, path: &str) -> String {
    let value = browser.data(surface, path);
    value.as_str().unwrap_or("").to_string()
}

fn find(app: &App, model: &str, domain: Domain) -> Res<i64> {
    let found = app.run(&Ctx::system(), |tx| tx.find(model, domain))?;
    found.ok_or_else(|| mbase::Error::Bug(format!("no such {model}")))
}

fn order_of(app: &App, code: &str, state: &str) -> Res<i64> {
    let own = field("partner_id.code")
        .eq(code)
        .and(field("state").eq(state));
    find(app, "purchase.order", own)
}

fn read(app: &App, model: &str, id: i64, name: &str) -> Res<String> {
    app.run(&Ctx::system(), |tx| tx.text(model, id, name))
}

fn rows(browser: &Browser, path: &str) -> usize {
    browser.data("main", path).as_arr().unwrap_or(&[]).len()
}

#[test]
fn everybody_sees_what_is_theirs() -> Res<()> {
    let app = office()?;
    let buyer = user(&app, "buyer", &[app_purchase::USER])?;
    let mut buyer = Browser::of(&app, buyer)?;
    for list in ["purchase.order", "purchase.order.line", "stock.reorder"] {
        for view in ["table", "board", "chart"] {
            buyer.visit(&format!("list/{list}?view={view}"))?;
            assert_eq!(text(&buyer, "main", "/notice"), "", "{list} as {view}");
            buyer.save(FOLDER, &format!("list_{list}_{view}"))?;
        }
        buyer.visit(&format!("list/{list}"))?;
        assert!(rows(&buyer, "/rows") > 0, "{list} is empty");
    }
    for report in ["purchase.vendors", "purchase.products"] {
        buyer.visit(&format!("report/{report}"))?;
        assert!(rows(&buyer, "/rows") > 0, "{report} is empty");
        buyer.save(FOLDER, &format!("report_{report}"))?;
    }
    buyer.visit("home")?;
    buyer.save(FOLDER, "home_buyer")
}

#[test]
fn our_own_money_comes_first_in_a_sum() -> Res<()> {
    let app = office()?;
    let buyer = user(&app, "buyer", &[app_purchase::USER])?;
    let mut buyer = Browser::of(&app, buyer)?;
    buyer.visit("list/purchase.order")?;
    let totals = buyer.data("main", "/totals");
    let total = totals.str("total")?;
    assert!(total.starts_with('₩') && total.contains(" · $"), "{total}");
    Ok(())
}

/// How much a buyer may order alone is for the administrator to say.
#[test]
fn the_limit_for_orders_stands_in_the_form_of_the_company() -> Res<()> {
    let app = office()?;
    let root = user(&app, "root", &["base.system"])?;
    let company = find(&app, "res.company", Domain::All)?;
    let admin = app.admin();
    let mut root = Browser::of(&admin, root)?;
    root.visit(&format!("form/res.company/{company}"))?;
    root.press("main", "edit", "action", &[])?;
    assert!(root.component("main", "purchase_limit").is_some());
    Ok(())
}

#[test]
fn the_forms_open() -> Res<()> {
    let app = office()?;
    let groups = [app_purchase::MANAGER, app_account::USER, app_stock::USER];
    let boss = user(&app, "boss", &groups)?;
    let buyer = user(&app, "buyer", &[app_purchase::USER])?;
    let mut boss = Browser::of(&app, boss)?;
    let mut buyer = Browser::of(&app, buyer)?;
    let gap = field("gap_entry_ids").is_set();
    let vendor = field("code").eq("DV01");
    let from_order = field("purchase_id").is_set();
    for (name, model, domain) in [
        ("order", "purchase.order", Domain::All),
        ("line", "purchase.order.line", field("kind").eq("item")),
        ("receipt", "stock.transfer", from_order),
        ("bill", "account.move", gap),
        ("vendor", "res.partner", vendor),
        ("product", "product.product", field("can_buy").eq(true)),
        ("template", "product.template", field("can_buy").eq(true)),
        ("need", "stock.reorder", Domain::All),
    ] {
        let id = find(&app, model, domain)?;
        for (who, browser) in [("boss", &mut boss), ("buyer", &mut buyer)] {
            browser.visit(&format!("form/{model}/{id}"))?;
            assert_ne!(text(browser, "main", "/title"), "", "{name} for {who}");
            browser.save(FOLDER, &format!("form_{name}_{who}"))?;
        }
    }
    for (code, state) in [
        ("DV04", "to_approve"),
        ("DV02", "sent"),
        ("DV01", "draft"),
        ("DV03", "confirmed"),
    ] {
        let id = order_of(&app, code, state)?;
        boss.visit(&format!("form/purchase.order/{id}"))?;
        boss.save(FOLDER, &format!("form_order_{state}"))?;
    }
    boss.visit("home")?;
    boss.save(FOLDER, "home_boss")
}

/// What is missing is ordered, comes, and is billed, all from the screens.
#[test]
fn from_the_need_to_the_bill() -> Res<()> {
    let app = office()?;
    let buyer = user(&app, "buyer", &[app_purchase::USER])?;
    let keeper = user(&app, "keeper", &[app_stock::USER])?;
    let clerk = user(&app, "clerk", &[app_account::USER])?;
    let mut buyer = Browser::of(&app, buyer)?;
    let mut keeper = Browser::of(&app, keeper)?;
    let mut clerk = Browser::of(&app, clerk)?;
    let short = field("suggested").gt(0);
    let need = find(&app, "stock.reorder", short)?;
    buyer.visit(&format!("form/stock.reorder/{need}"))?;
    buyer.press("main", "run_order", "action", &[])?;
    let place = buyer.location();
    let order: i64 = place
        .rsplit('/')
        .next()
        .and_then(|id| id.parse().ok())
        .ok_or_else(|| mbase::Error::Bug(format!("no order at {place}")))?;
    assert!(place.starts_with("form/purchase.order/"), "{place}");
    buyer.press("main", "run_confirm", "action", &[])?;
    assert!(
        buyer.notice().contains("발주했습니다"),
        "{}",
        buyer.notice()
    );
    assert_eq!(read(&app, "purchase.order", order, "state")?, "confirmed");
    buyer.save(FOLDER, "task_ordered")?;
    let receipt = find(&app, "stock.transfer", field("purchase_id").eq(order))?;
    keeper.visit(&format!("form/stock.transfer/{receipt}"))?;
    keeper.press("main", "run_complete", "action", &[])?;
    assert_eq!(read(&app, "stock.transfer", receipt, "state")?, "done");
    buyer.visit(&format!("form/purchase.order/{order}"))?;
    buyer.press("main", "run_bill", "action", &[])?;
    assert!(buyer.has("dialog"));
    assert_eq!(buyer.data("dialog", "/answers/ahead"), Json::Bool(false));
    buyer.put("dialog", "/answers/ref", Json::from("모의-2500"));
    buyer.save(FOLDER, "dialog_bill")?;
    buyer.press("dialog", "run_bill", "action", &[])?;
    let place = buyer.location();
    assert!(place.starts_with("form/account.move/"), "{place}");
    let said = buyer.notice();
    assert!(said.contains("회계에서 전기하면"), "{said}"); // it isn't up to him
    // The accountant finds it among the drafts.
    clerk.visit(&place)?;
    clerk.press("main", "run_post", "action", &[])?;
    let state = read(&app, "purchase.order", order, "invoice_state")?;
    assert_eq!(state, "billed");
    clerk.save(FOLDER, "task_posted")?;
    buyer.visit(&format!("form/purchase.order/{order}"))?;
    buyer.save(FOLDER, "task_done")
}

fn record(id: i64) -> Json {
    Json::obj(vec![
        ("id", Json::from(id.to_string())),
        ("label", Json::from("")),
    ])
}

/// Types something into a cell of the items and leaves it.
fn fill_cell(browser: &mut Browser, row: usize, cell: &str, value: Json) -> Res<()> {
    let path = format!("/draft/line_ids/{row}");
    let id = text(browser, "main", &format!("{path}/id"));
    browser.put("main", &format!("{path}/cells/{cell}"), value);
    let adds = [("row", id.as_str()), ("field", cell), ("op", "set")];
    browser.press("main", "line_ids", "onChange", &adds)?;
    Ok(())
}

fn add_line(browser: &mut Browser, row: usize) -> Res<()> {
    let id = format!("new_{row}");
    let table = browser.component("main", "line_ids").unwrap();
    let line = Json::obj(vec![
        ("id", Json::from(id.as_str())),
        ("kind", Json::from("item")),
        ("cells", table.get("newLine").cloned().unwrap()),
    ]);
    let rows = browser.data("main", "/draft/line_ids");
    let mut rows = rows.as_arr().unwrap().to_vec();
    rows.push(line);
    browser.put("main", "/draft/line_ids", Json::Arr(rows));
    let adds = [("row", id.as_str()), ("field", ""), ("op", "add")];
    browser.press("main", "line_ids", "onChange", &adds)?;
    Ok(())
}

/// The quantity decides the price of the vendor until somebody types another one.
#[test]
fn what_was_agreed_on_is_saved_as_it_was_shown() -> Res<()> {
    let app = office()?;
    let buyer = user(&app, "buyer", &[app_purchase::USER])?;
    let mut buyer = Browser::of(&app, buyer)?;
    let paper = find(&app, "product.product", field("code").eq("PAP-A4-75"))?;
    let pens = find(&app, "product.product", field("code").eq("PEN-HI"))?;
    buyer.visit("list/purchase.order")?;
    buyer.press("main", "new", "action", &[])?;
    let vendor = find(&app, "res.partner", field("code").eq("DV01"))?;
    buyer.put("main", "/draft/partner_id", record(vendor));
    buyer.press("main", "partner_id", "onChange", &[])?;
    for (row, product) in [paper, pens, pens].into_iter().enumerate() {
        add_line(&mut buyer, row)?;
        fill_cell(&mut buyer, row, "product_id", record(product))?;
    }
    fill_cell(&mut buyer, 0, "discount", Json::from("3"))?;
    fill_cell(&mut buyer, 1, "unit_price", Json::from("2750"))?;
    fill_cell(&mut buyer, 1, "quantity", Json::from("20"))?;
    let names = ["unit_price", "discount", "untaxed"];
    let mut shown = Vec::new();
    for row in 0..3 {
        for name in names {
            let path = format!("/draft/line_ids/{row}/cells/{name}");
            shown.push(dec(&text(&buyer, "main", &path)));
        }
    }
    assert_eq!(shown[1], dec("3"));
    assert_eq!(shown[3..6], [dec("2750"), dec("0"), dec("55000")]);
    assert!(shown.iter().filter(|value| value.is_zero()).count() == 2);
    buyer.press("main", "save", "action", &[])?;
    let place = buyer.location();
    let id = place.split('?').next().and_then(|it| it.rsplit('/').next());
    let id: i64 = id.and_then(|id| id.parse().ok()).unwrap();
    let saved = app.run(&Ctx::system(), |tx| {
        let mut saved = Vec::new();
        for line in tx.links("purchase.order", id, "line_ids")? {
            for name in names {
                saved.push(tx.dec("purchase.order.line", line, name)?);
            }
        }
        Ok(saved)
    })?;
    assert_eq!(saved, shown);
    Ok(())
}

#[test]
fn a_manager_answers_a_request() -> Res<()> {
    let app = office()?;
    let boss = user(&app, "boss", &[app_purchase::MANAGER])?;
    let mut boss = Browser::of(&app, boss)?;
    let order = order_of(&app, "DV04", "to_approve")?;
    boss.visit(&format!("form/purchase.order/{order}"))?;
    boss.press("main", "run_reject", "action", &[])?;
    assert!(boss.has("dialog"));
    boss.press("dialog", "run_reject", "action", &[])?;
    // Not without a reason.
    assert!(boss.has("dialog"));
    boss.save(FOLDER, "dialog_reject")?;
    boss.put(
        "dialog",
        "/answers/reason",
        Json::from("다음 분기에 다시 보겠습니다"),
    );
    boss.press("dialog", "run_reject", "action", &[])?;
    assert_eq!(read(&app, "purchase.order", order, "state")?, "cancelled");
    let shown = boss.data("main", "").to_string();
    assert!(shown.contains("다음 분기에 다시"), "{shown}");
    Ok(())
}

#[test]
fn an_accountant_takes_an_order_onto_a_bill() -> Res<()> {
    let app = office()?;
    let clerk = user(&app, "clerk", &[app_account::USER])?;
    let mut clerk = Browser::of(&app, clerk)?;
    let bill = app.run(&Ctx::system(), |tx| {
        let paper = app_base::demo::partner(tx, "DV01")?;
        let vals = vals! { "partner_id" => paper, "invoice_date" => tx.today() };
        app_account::invoice::create(tx, app_account::entry::Kind::PurchaseBill, vals, vec![])
    })?;
    clerk.visit(&format!("form/account.move/{bill}"))?;
    clerk.press("main", "run_take_orders", "action", &[])?;
    assert!(clerk.has("dialog"));
    let path = "/answers/lines/0/cells/quantity";
    assert_eq!(text(&clerk, "dialog", path), "40");
    clerk.save(FOLDER, "dialog_take")?;
    clerk.put("dialog", path, Json::from("30"));
    clerk.press("dialog", "run_take_orders", "action", &[])?;
    assert!(!clerk.has("dialog"), "{}", clerk.data("dialog", ""));
    let left = app.run(&Ctx::system(), |tx| {
        let own = field("bill_item_ids.item_of").eq(bill);
        let line = tx.find("purchase.order.line", own)?.unwrap();
        tx.dec("purchase.order.line", line, "to_bill")
    })?;
    assert_eq!(left, dec("10"));
    clerk.save(FOLDER, "task_taken")?;

    let other = app.run(&Ctx::system(), |tx| {
        let nobody = tx.create("res.partner", vals! { "name" => "주식회사 새공급" })?;
        let vals = vals! { "partner_id" => nobody, "invoice_date" => tx.today() };
        app_account::invoice::create(tx, app_account::entry::Kind::PurchaseBill, vals, vec![])
    })?;
    clerk.visit(&format!("form/account.move/{other}"))?;
    clerk.press("main", "run_take_orders", "action", &[])?;
    assert!(!clerk.has("dialog"));
    assert!(
        clerk.notice().contains("발주가 없습니다"),
        "{}",
        clerk.notice()
    );
    Ok(())
}

/// Somebody writes an order by hand, and the prices of the vendor appear before it is saved.
#[test]
fn an_order_is_written_by_hand() -> Res<()> {
    let app = office()?;
    let buyer = user(&app, "buyer", &[app_purchase::USER])?;
    let mut browser = Browser::of(&app, buyer)?;
    browser.visit("form/purchase.order/new")?;
    browser.save(FOLDER, "form_new_order")?;
    let vendor = find(&app, "res.partner", field("code").eq("DV01"))?;
    let paper = find(&app, "product.product", field("code").eq("PAP-A4-75"))?;
    let reference = |id: i64| {
        Json::obj(vec![
            ("id", Json::from(id.to_string())),
            ("label", Json::from("-")),
        ])
    };
    browser.put("main", "/draft/partner_id", reference(vendor));
    let line = Json::obj(vec![
        ("id", Json::from("new_1")),
        ("kind", Json::from("item")),
        (
            "cells",
            Json::obj(vec![
                ("product_id", reference(paper)),
                ("quantity", Json::from("50")),
            ]),
        ),
    ]);
    browser.put("main", "/draft/line_ids", Json::Arr(vec![line]));
    browser.press("main", "save", "action", &[])?;
    let place = browser.location();
    assert!(
        place != "form/purchase.order/new",
        "{}",
        browser.data("main", "")
    );
    browser.save(FOLDER, "form_written_order")?;
    let made = app.run(&Ctx::system(), |tx| {
        let made = tx.page(
            "purchase.order",
            &Query::new(Domain::All).order("id desc").page(0, 1),
        )?;
        let line = tx.links("purchase.order", made[0], "line_ids")?[0];
        Ok([
            tx.dec("purchase.order.line", line, "unit_price")?
                .to_string(),
            tx.link_label("purchase.order.line", line, "unit_id")?,
        ])
    })?;
    assert_eq!(made, ["18200", "박스(5권)"]);
    Ok(())
}

#[test]
fn only_what_is_possible_is_offered() -> Res<()> {
    let app = office()?;
    let boss = user(&app, "boss", &[app_purchase::MANAGER])?;
    let mut boss = Browser::of(&app, boss)?;
    let is_offered = |browser: &Browser| {
        ["run_cancel", "run_stop", "run_delete", "run_approve"]
            .map(|button| browser.component("main", button).is_some())
    };
    for (code, state, offered) in [
        ("DV01", "draft", [true, false, true, false]),
        ("DV04", "to_approve", [true, false, true, true]),
        ("DV05", "confirmed", [true, false, false, false]),
    ] {
        let own = field("partner_id.code")
            .eq(code)
            .and(field("state").eq(state))
            .and(field("receipt_state").ne("full"));
        let id = find(&app, "purchase.order", own)?;
        boss.visit(&format!("form/purchase.order/{id}"))?;
        assert_eq!(is_offered(&boss), offered, "{code}");
    }
    for (state, offered) in [
        ("partial", [false, true, false, false]),
        ("full", [false, false, false, false]),
    ] {
        let id = find(&app, "purchase.order", field("receipt_state").eq(state))?;
        boss.visit(&format!("form/purchase.order/{id}"))?;
        assert_eq!(is_offered(&boss), offered, "{state}");
    }
    Ok(())
}

#[test]
fn several_needs_become_orders_at_once() -> Res<()> {
    let app = office()?;
    app.run(&Ctx::system(), |tx| {
        for code in ["PCK-LBL", "PEN-HB"] {
            let rule = field("product_id.code").eq(code);
            let rule = tx.find("stock.reorder", rule)?.unwrap();
            tx.write(
                "stock.reorder",
                &[rule],
                vals! { "min" => 5000, "max" => 5000 },
            )?;
        }
        Ok(())
    })?;
    let buyer = user(&app, "buyer", &[app_purchase::USER])?;
    let mut buyer = Browser::of(&app, buyer)?;
    buyer.visit("list/stock.reorder?facets=short")?;
    let short = app.run(&Ctx::system(), |tx| {
        tx.search("stock.reorder", field("suggested").gt(0))
    })?;
    assert_eq!(short.len(), 3);
    let chosen: Vec<Json> = short.iter().map(|id| Json::from(id.to_string())).collect();
    buyer.put("main", "/list/selection", Json::Arr(chosen));
    buyer.press("main", "order", "action", &[])?;
    let left = app.run(&Ctx::system(), |tx| app_stock::reorder::needs(tx, None))?;
    assert_eq!(left, Vec::new(), "{}", buyer.notice());
    buyer.save(FOLDER, "task_reordered")
}

/// Enter in the last quantity makes one more line, and whoever saves then has nothing to put into it.
#[test]
fn the_line_after_the_last_one_is_left_out() -> Res<()> {
    let app = office()?;
    let buyer = user(&app, "buyer", &[app_purchase::USER])?;
    let mut buyer = Browser::of(&app, buyer)?;
    let paper = find(&app, "product.product", field("code").eq("PAP-A4-75"))?;
    let vendor = find(&app, "res.partner", field("code").eq("DV01"))?;
    buyer.visit("form/purchase.order/new")?;
    let table = buyer.component("main", "line_ids").unwrap();
    let columns = table.get("columns").unwrap().to_string();
    assert!(columns.contains("\"quantity\""), "{columns}");
    assert!(!columns.contains("받은 수량"), "nothing has come yet");
    buyer.put("main", "/draft/partner_id", record(vendor));
    buyer.press("main", "partner_id", "onChange", &[])?;
    add_line(&mut buyer, 0)?;
    fill_cell(&mut buyer, 0, "product_id", record(paper))?;
    add_line(&mut buyer, 1)?;
    buyer.press("main", "save", "action", &[])?;
    assert_eq!(text(&buyer, "main", "/notice"), "");
    let made = buyer.location().replace("form/purchase.order/", "");
    let made = made.split('?').next().unwrap_or("").parse::<i64>();
    let made = made.map_err(|_| mbase::Error::Bug(buyer.location()))?;
    let lines = app.run(&Ctx::system(), |tx| {
        tx.links("purchase.order", made, "line_ids")
    })?;
    assert_eq!(lines.len(), 1);

    // Somebody has written a quantity there, so something is missing, and it says where.
    buyer.visit(&format!("form/purchase.order/{made}"))?;
    buyer.press("main", "edit", "action", &[])?;
    add_line(&mut buyer, 1)?;
    fill_cell(&mut buyer, 1, "quantity", Json::from("5"))?;
    buyer.press("main", "save", "action", &[])?;
    let error = "/draft/line_ids/1/errors/product_id";
    assert_eq!(text(&buyer, "main", error), "'상품'을 고르십시오.");
    Ok(())
}

/// Some rolls of string went back after they were billed, so this order waits for money and not for a bill.
#[test]
fn an_order_with_a_refund_to_come_waits_for_no_bill() -> Res<()> {
    let app = office()?;
    let refund = find(&app, "purchase.order", field("invoice_state").eq("refund"))?;
    let buyer = user(&app, "buyer", &[app_purchase::USER])?;
    let mut buyer = Browser::of(&app, buyer)?;
    buyer.visit("home")?;
    let work = buyer.data("main", "/queues/purchase.bill/items");
    let work = work.as_arr().unwrap_or(&[]).to_vec();
    assert!(!work.is_empty());
    for item in &work {
        let told = |name: &str| {
            item.get(name)
                .and_then(Json::as_str)
                .unwrap_or("")
                .to_string()
        };
        assert_ne!(told("id"), refund.to_string());
        assert!(!told("amount").contains('-'), "{}", told("amount"));
    }
    assert_eq!(text(&buyer, "main", "/stats/purchase.refund/value"), "1건");
    let list = text(&buyer, "main", "/stats/purchase.refund/location");
    buyer.visit(&list)?;
    assert_eq!(rows(&buyer, "/rows"), 1);
    Ok(())
}

#[test]
fn an_order_without_lines_is_edited_first() -> Res<()> {
    let app = office()?;
    let buyer = user(&app, "buyer", &[app_purchase::USER])?;
    let mut browser = Browser::of(&app, buyer)?;
    let vendor = find(&app, "res.partner", field("code").eq("DV01"))?;
    let written = order_of(&app, "DV01", "draft")?;
    let empty = app.run(&Ctx::user(buyer), |tx| {
        tx.create("purchase.order", vals! { "partner_id" => vendor })
    })?;
    for (id, is_first) in [(empty, true), (written, false)] {
        browser.visit(&format!("form/purchase.order/{id}"))?;
        let edit = browser.component("main", "edit").unwrap();
        assert_eq!(edit.str("variant").ok() == Some("primary"), is_first);
    }
    Ok(())
}

#[test]
fn a_part_of_a_contract_is_taken_onto_a_bill() -> Res<()> {
    let app = office()?;
    let (order, bill) = app.run(&Ctx::system(), |tx| {
        let vals =
            vals! { "name" => "외주 가공", "type" => "service", "purchase_basis" => "amount" };
        let work = tx.create("product.product", vals)?;
        let shop = tx.create("res.partner", vals! { "name" => "가온정밀" })?;
        let company = tx.company().unwrap();
        tx.set("res.company", company, "purchase_limit", 0)?;
        let order = crate::shared::ordered(tx, shop, &[(work, "1", "26000000")])?;
        let vals = vals! { "partner_id" => shop, "invoice_date" => tx.today() };
        let kind = app_account::entry::Kind::PurchaseBill;
        Ok((order, app_account::invoice::create(tx, kind, vals, vec![])?))
    })?;
    let clerk = user(&app, "clerk", &[app_account::USER])?;
    let mut clerk = Browser::of(&app, clerk)?;
    clerk.visit(&format!("form/account.move/{bill}"))?;
    clerk.press("main", "run_take_orders", "action", &[])?;
    let path = "/answers/lines/0/cells/amount";
    assert_eq!(text(&clerk, "dialog", path), "26000000");
    clerk.save(FOLDER, "dialog_take_amount")?;
    clerk.put("dialog", path, Json::from("10000000"));
    clerk.press("dialog", "run_take_orders", "action", &[])?;
    assert!(!clerk.has("dialog"), "{}", clerk.data("dialog", ""));
    let buyer = user(&app, "buyer", &[app_purchase::USER])?;
    let mut buyer = Browser::of(&app, buyer)?;
    buyer.visit(&format!("form/purchase.order/{order}"))?;
    let shown = buyer.data("main", "").to_string();
    // With tax, still to be billed.
    assert!(shown.contains("₩17,600,000"), "{shown}");
    buyer.save(FOLDER, "form_order_amount")
}
