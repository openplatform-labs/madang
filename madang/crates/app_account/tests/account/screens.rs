//! The screens with the program behind them.

use crate::hands::*;
use crate::setup::*;
use app_account::entry::{LINE, MODEL};
use app_account::{MANAGER, READER, USER, payment};
use mbase::{Json, Res};
use mkernel::*;
use mui::App;
use mui::testing::{Browser, open, user};

const OUT: &str = env!("CARGO_TARGET_TMPDIR");

const LISTS: [&str; 11] = [
    "account.sale",
    "account.purchase",
    "account.move",
    "account.move.line",
    "account.payment",
    "account.match",
    "account.account",
    "account.journal",
    "account.tax",
    "account.payment.term",
    "account.settings",
];

const REPORTS: [&str; 8] = [
    "receivable",
    "payable",
    "income",
    "balance",
    "trial",
    "vat",
    "ledger",
    "partners",
];

fn office() -> Res<App> {
    let app = open(MODULES)?;
    app.run(&Ctx::system(), app_account::demo::load)?;
    Ok(app)
}

fn find(app: &App, model: &str, domain: Domain) -> Res<i64> {
    let found = app.run(&Ctx::system(), |tx| tx.find(model, domain))?;
    Ok(found.unwrap())
}

fn invoice(app: &App, number: &str) -> Res<i64> {
    find(app, MODEL, field("name").eq(number))
}

/// The words of the record that a dialog proposes.
fn chosen(browser: &Browser, param: &str) -> String {
    let answer = browser.data("dialog", &format!("/answers/{param}"));
    answer.str("label").unwrap_or("").to_string()
}

#[test]
fn a_draft_says_once_that_it_is_one() -> Res<()> {
    let app = office()?;
    let ids = app.run(&Ctx::system(), |tx| {
        let partner = partner(tx, "가온상사")?;
        let bill = draft(
            tx,
            app_account::entry::Kind::SaleInvoice,
            partner,
            "2026-12-20",
            vec![item("종이", "1", "100")],
        )?;
        Ok([bill, tx.create(MODEL, vals! { "kind" => "entry" })?])
    })?;
    let writer = user(&app, "writer", &[USER])?;
    let mut browser = Browser::of(&app, writer)?;
    let mut header = |id: i64| -> Res<[String; 3]> {
        browser.visit(&format!("form/account.move/{id}"))?;
        Ok(["/kind", "/title", "/badge/text"].map(|path| words(&browser, path)))
    };
    let [bill, entry] = ids;
    assert_eq!(header(bill)?, ["매출 송장", "가온상사", "초안"]);
    // One without a partner has nothing but its kind.
    assert_eq!(header(entry)?, ["", "일반 전표", "초안"]);
    Ok(())
}

/// Two bills with one number are perhaps the same bill. Two invoices for one order of a customer are not.
#[test]
fn only_a_bill_of_others_is_suspected_to_be_there_twice() -> Res<()> {
    use app_account::entry::Kind;
    let app = office()?;
    let writer = user(&app, "writer", &[USER])?;
    let mut browser = Browser::of(&app, writer)?;
    for (kind, is_warned) in [(Kind::PurchaseBill, true), (Kind::SaleInvoice, false)] {
        let second = app.run(&Ctx::system(), |tx| {
            let partner = partner(tx, "가온상사")?;
            let mut last = 0;
            for _ in 0..2 {
                let items = vec![item("종이", "1", "100")];
                last = draft(tx, kind, partner, "2026-12-20", items)?;
                tx.set(MODEL, last, "ref", "A-17")?;
            }
            Ok(last)
        })?;
        browser.visit(&format!("form/account.move/{second}"))?;
        assert_eq!(browser.component("main", "warning").is_some(), is_warned);
    }
    Ok(())
}

#[test]
fn every_list_has_something_to_show() -> Res<()> {
    let app = office()?;
    let reader = user(&app, "reader", &[READER])?;
    let mut browser = Browser::of(&app, reader)?;
    for list in LISTS {
        browser.visit(&format!("list/{list}"))?;
        let shown = rows(&browser);
        assert!(!shown.is_empty(), "{list} is empty");
        browser.save(OUT, &format!("list_{list}"))?;
        let first = shown[0].str("id")?.to_string();
        browser.press("main", "table", "onOpen", &[("id", &first)])?;
        assert!(browser.location().starts_with("form/"), "{list}");
        browser.save(OUT, &format!("form_{list}"))?;
    }
    for list in ["account.sale", "account.purchase"] {
        browser.visit(&format!("list/{list}?view=chart"))?;
        browser.save(OUT, &format!("chart_{list}"))?;
    }
    Ok(())
}

#[test]
fn every_report_answers_without_a_question() -> Res<()> {
    let app = office()?;
    let reader = user(&app, "reader", &[READER])?;
    let mut browser = Browser::of(&app, reader)?;
    let cash = find(&app, "account.account", field("code").eq("1020"))?;
    for report in REPORTS {
        browser.visit(&format!("report/account.{report}"))?;
        if report == "ledger" {
            browser.visit(&format!("report/account.ledger?account={cash}"))?;
        }
        assert!(!rows(&browser).is_empty(), "{report} is empty");
        browser.save(OUT, &format!("account_{report}"))?;
    }
    Ok(())
}

#[test]
fn a_figure_of_a_report_leads_to_its_entries() -> Res<()> {
    let app = office()?;
    let reader = user(&app, "reader", &[READER])?;
    let mut browser = Browser::of(&app, reader)?;
    browser.visit("report/account.receivable")?;
    let first = rows(&browser)[0].str("id")?.to_string();
    browser.press("main", "table", "onOpen", &[("id", &first)])?;
    assert!(
        browser.location().starts_with("list/"),
        "{}",
        browser.location()
    );
    let shown = rows(&browser);
    assert!(!shown.is_empty());
    assert!(words(&browser, "/crumbs/0/location").starts_with("report/account.receivable"));
    // A line by itself says little, so its entry opens.
    let line = shown[0].str("id")?.to_string();
    let entry = app.run(&Ctx::system(), |tx| {
        tx.link(LINE, line.parse().unwrap(), "move_id")
    })?;
    browser.press("main", "table", "onOpen", &[("id", &line)])?;
    let wanted = format!("form/{MODEL}/{}", entry.unwrap());
    assert!(
        browser.location().starts_with(&wanted),
        "{}",
        browser.location()
    );
    Ok(())
}

#[test]
fn a_new_document_is_named_after_the_list_it_starts_from() -> Res<()> {
    let app = office()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let mut browser = Browser::of(&app, clerk)?;
    for (list, title, first) in [
        ("account.sale", "새 매출 송장", "partner_id"),
        ("account.purchase", "새 매입 청구서", "partner_id"),
        ("account.move", "새 전표", "kind"),
    ] {
        browser.visit(&format!("list/{list}"))?;
        press(&mut browser, "new")?;
        assert_eq!(words(&browser, "/title"), title);
        let main = browser.component("main", "section_main").unwrap();
        let fields = main.get("children").unwrap().as_arr().unwrap();
        let is_shown = |id: &&Json| {
            let field = browser.component("main", id.as_str().unwrap()).unwrap();
            field.str("component").unwrap() != "Notice"
        };
        let field = fields.iter().find(is_shown).unwrap();
        assert_eq!(field.as_str(), Some(first), "{list}");
        assert_eq!(browser.data("shell", "/active").as_str(), Some(list));
    }
    Ok(())
}

#[test]
fn an_invoice_says_only_what_is_known_and_counts() -> Res<()> {
    let app = office()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let mut browser = Browser::of(&app, clerk)?;
    let mut seen = |which: Domain| -> Res<(bool, bool)> {
        let kinds = field("kind").is_in(["sale_invoice", "purchase_bill"]);
        let id = find(&app, MODEL, kinds.and(which))?;
        browser.visit(&format!("form/account.move/{id}"))?;
        let sums = browser.data("main", "/sums").to_string();
        let entries = browser.component("main", "line_ids");
        let has_foreign = entries.is_some_and(|it| it.to_string().contains("amount_currency"));
        Ok((sums.contains("남은 금액"), has_foreign))
    };
    let posted = || field("state").eq("posted");
    assert_eq!(seen(field("state").eq("draft"))?, (false, false));
    assert_eq!(
        seen(posted().and(field("is_foreign").eq(false)))?,
        (true, false)
    );
    assert_eq!(
        seen(posted().and(field("is_foreign").eq(true)))?,
        (true, true)
    );
    Ok(())
}

#[test]
fn an_invoice_names_the_number_and_the_address_that_the_paper_needs() -> Res<()> {
    let app = office()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let mut browser = Browser::of(&app, clerk)?;
    let to_company = field("partner_id.business_number").is_set();
    let id = find(&app, MODEL, field("state").eq("draft").and(to_company))?;
    // The invoice goes to a contact. The company behind it has the number.
    let (number, address) = app.run(&Ctx::system(), |tx| {
        let company = tx.link(MODEL, id, "partner_id")?;
        let vals = vals! { "name" => "재무팀", "type" => "contact", "parent_id" => company };
        let contact = tx.create("res.partner", vals)?;
        tx.set(MODEL, id, "partner_id", contact)?;
        let number = tx.text(MODEL, id, "partner_id.commercial_id.business_number")?;
        Ok((number, tx.text(MODEL, id, "partner_id.address")?))
    })?;
    assert!(!number.is_empty() && !address.is_empty());
    browser.visit(&format!("form/account.move/{id}"))?;
    let page = browser.data("main", "/shown").to_string();
    assert!(page.contains(&number) && page.contains(&address), "{page}");
    Ok(())
}

#[test]
fn a_payment_leads_to_its_entry() -> Res<()> {
    let app = office()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let mut browser = Browser::of(&app, clerk)?;
    let id = find(&app, "account.payment", field("move_id").is_set())?;
    let entry = app
        .run(&Ctx::system(), |tx| {
            tx.link("account.payment", id, "move_id")
        })?
        .unwrap();
    browser.visit(&format!("form/account.payment/{id}"))?;
    let facts = browser.data("main", "/facts").to_string();
    assert!(
        facts.contains(&format!("form/account.move/{entry}")),
        "{facts}"
    );
    Ok(())
}

#[test]
fn what_an_entry_is_matched_with_is_one_click_away() -> Res<()> {
    let app = office()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let mut browser = Browser::of(&app, clerk)?;
    let paid = field("payment_ids").is_set();
    let id = find(&app, MODEL, paid.and(field("credit_match_ids").is_set()))?;
    browser.visit(&format!("form/account.move/{id}"))?;
    let table = browser.component("main", "credit_match_ids").unwrap();
    let columns = table.get("columns").unwrap().as_arr().unwrap();
    let opens = |name: &str| {
        let column = columns.iter().find(|it| it.str("field").unwrap() == name);
        column.unwrap().get("opens").and_then(|it| it.as_str())
    };
    assert_eq!(opens("debit_move_id"), Some("form/account.move"));
    assert_eq!(opens("date"), None);
    Ok(())
}

#[test]
fn only_what_can_be_taken_back_has_a_button_for_it() -> Res<()> {
    let app = office()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let mut browser = Browser::of(&app, clerk)?;
    let mut button = |which: Domain| -> Res<Option<String>> {
        let id = find(&app, MODEL, field("state").eq("posted").and(which))?;
        browser.visit(&format!("form/account.move/{id}"))?;
        let found = browser.component("main", "run_reverse");
        Ok(found.map(|it| it.str("label").unwrap().to_string()))
    };
    let kind = |kind: &str| field("kind").eq(kind);
    assert_eq!(button(kind("sale_invoice"))?.as_deref(), Some("환불"));
    assert_eq!(button(kind("sale_refund"))?, None);
    let paid = button(field("payment_ids").is_set())?;
    assert_eq!(paid.as_deref(), Some("수금·지급 되돌리기"));
    let ids = app.run(&Ctx::system(), |tx| {
        let paid = tx.find(MODEL, field("payment_ids").is_set())?.unwrap();
        tx.run_action(MODEL, "reverse", &[paid], &vals! {})?;
        let back = tx.find(MODEL, field("reversed_id").eq(paid))?.unwrap();
        Ok([paid, back])
    })?;
    for id in ids {
        assert_eq!(button(field("id").eq(id))?, None);
    }
    Ok(())
}

#[test]
fn an_invoice_is_written_posted_and_paid() -> Res<()> {
    let app = office()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let mut browser = Browser::of(&app, clerk)?;
    let buyer = find(&app, "res.partner", field("code").eq("DC05"))?;
    let service = find(&app, "product.product", field("code").eq("SVC-DLV"))?;
    browser.visit("list/account.sale")?;
    press(&mut browser, "new")?;
    fill(&mut browser, "partner_id", record(buyer))?;
    fill(&mut browser, "invoice_date", Json::from("2026-12-20"))?;
    // Thirty days, as agreed with this one.
    assert_eq!(words(&browser, "/draft/due"), "2027-01-19");
    add_line(&mut browser, "item_ids")?;
    fill_cell(&mut browser, "item_ids", 0, "product_id", record(service))?;
    fill_cell(&mut browser, "item_ids", 0, "quantity", Json::from("3"))?;
    let cells = "/draft/item_ids/0/cells";
    assert_eq!(words(&browser, &format!("{cells}/unit_price")), "3500");
    assert_eq!(words(&browser, &format!("{cells}/untaxed")), "10500");
    let account = words(&browser, &format!("{cells}/account_id"));
    assert_eq!(account, "4030 용역매출");
    fill_cell(&mut browser, "item_ids", 0, "discount", Json::from("10"))?;
    fill_cell(&mut browser, "item_ids", 0, "discount", Json::from("0"))?;
    browser.save(OUT, "account_form_invoice_new")?;
    press(&mut browser, "save")?;
    press(&mut browser, "run_post")?;
    let place = browser.location();
    let number = "SI/2026/00014";
    let id = invoice(&app, number)?;
    assert!(place.starts_with(&format!("form/{MODEL}/{id}")), "{place}");
    press(&mut browser, "run_pay")?;
    assert!(browser.has("dialog"));
    assert_eq!(chosen(&browser, "journal"), "보통예금");
    assert_eq!(
        browser.data("dialog", "/answers/amount").as_str(),
        Some("11550")
    );
    browser.save(OUT, "account_dialog_pay")?;
    browser.put("dialog", "/answers/amount", Json::from("5,000"));
    browser.press("dialog", "run_pay", "action", &[])?;
    assert!(!browser.has("dialog"));
    let rest = app.run(&Ctx::system(), |tx| {
        assert_eq!(tx.dec(MODEL, id, "total")?, dec("11550"));
        tx.dec(MODEL, id, "residual")
    })?;
    assert_eq!(rest, dec("6550"));
    browser.visit(&place)?;
    browser.save(OUT, "account_form_invoice_partial")
}

#[test]
fn a_company_with_one_currency_is_not_asked_for_it() -> Res<()> {
    let app = open(MODULES)?;
    let clerk = user(&app, "clerk", &[USER])?;
    let mut browser = Browser::of(&app, clerk)?;
    browser.visit("list/account.move")?;
    press(&mut browser, "new")?;
    let table = browser.component("main", "line_ids").unwrap();
    let columns = table.get("columns").unwrap().as_arr().unwrap().iter();
    let fields: Vec<&str> = columns.map(|it| it.str("field").unwrap()).collect();
    assert!(fields.contains(&"debit"));
    assert!(!fields.contains(&"currency_id") && !fields.contains(&"amount_currency"));
    Ok(())
}

#[test]
fn a_general_entry_is_written_line_by_line() -> Res<()> {
    let app = office()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let mut browser = Browser::of(&app, clerk)?;
    let food = find(&app, "account.account", field("code").eq("6030"))?;
    let cash = find(&app, "account.account", field("code").eq("1010"))?;
    browser.visit("list/account.move")?;
    press(&mut browser, "new")?;
    for (row, account, side, amount) in [(0, food, "debit", "42000"), (1, cash, "credit", "41000")]
    {
        add_line(&mut browser, "line_ids")?;
        fill_cell(&mut browser, "line_ids", row, "account_id", record(account))?;
        fill_cell(&mut browser, "line_ids", row, side, Json::from(amount))?;
    }
    // The sums tell while writing what is still missing.
    let sums = |browser: &Browser| {
        let sums = browser.data("main", "/sums_balance");
        let rows = sums.as_arr().unwrap().iter();
        let text = |it: &Json, name: &str| it.str(name).unwrap().to_string();
        rows.map(|it| (text(it, "label"), text(it, "value")))
            .collect::<Vec<_>>()
    };
    let said = |label: &str, value: &str| (label.to_string(), value.to_string());
    assert_eq!(
        sums(&browser),
        [
            said("차변 합계", "₩42,000"),
            said("대변 합계", "₩41,000"),
            said("차이", "₩1,000"),
        ]
    );
    let is_told = |browser: &Browser, column: &str| {
        let table = browser.component("main", "line_ids").unwrap();
        table.to_string().contains(&format!("\"{column}\""))
    };
    assert!(is_told(&browser, "amount_currency"), "an input for dollars");
    press(&mut browser, "save")?;
    assert!(!is_told(&browser, "amount_currency"), "all of it is in won");
    let place = browser.location();
    press(&mut browser, "run_post")?;
    let notice = browser.notice();
    assert!(notice.contains("차변"), "{notice}");
    press(&mut browser, "edit")?;
    fill_cell(&mut browser, "line_ids", 1, "credit", Json::from("42000"))?;
    press(&mut browser, "save")?;
    press(&mut browser, "run_post")?;
    browser.visit(&place)?;
    browser.save(OUT, "account_form_entry")?;
    let posted = field("kind").eq("entry").and(field("state").eq("posted"));
    let last = app.run(&Ctx::system(), |tx| {
        let last = tx.page(MODEL, &Query::new(posted).order("id desc").page(0, 1))?;
        tx.dec(MODEL, last[0], "book_total")
    })?;
    assert_eq!(last, dec("42000"));
    Ok(())
}

/// Money that came in without a word about what it is for.
#[test]
fn an_advance_is_matched_in_the_dialog() -> Res<()> {
    let app = office()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let id = invoice(&app, "SI/2026/00012")?;
    let mut browser = Browser::of(&app, clerk)?;
    browser.visit(&format!("form/{MODEL}/{id}"))?;
    press(&mut browser, "run_match")?;
    assert!(!browser.has("dialog"), "there is nothing to match yet");
    let told = browser.notice();
    assert!(told.contains("맞출 내역이 없습니다"), "{told}");
    app.run(&Ctx::user(clerk), |tx| {
        let vals = vals! {
            "direction" => "in",
            "partner_id" => tx.link(MODEL, id, "partner_id")?,
            "amount" => dec("100000"),
        };
        let paid = tx.create(payment::MODEL, vals)?;
        tx.run_action(payment::MODEL, "post", &[paid], &vals! {})
    })?;
    browser.visit(&format!("form/{MODEL}/{id}"))?;
    press(&mut browser, "run_match")?;
    let shown = browser.data("dialog", "/answers/rows").to_string();
    assert!(shown.contains("남은 금액 100,000"), "{shown}");
    browser.save(OUT, "account_dialog_match")?;
    browser.press("dialog", "run_match", "action", &[])?;
    let rest = |app: &App| app.run(&Ctx::system(), |tx| tx.dec(MODEL, id, "residual"));
    assert_eq!(rest(&app)?, dec("744800"));
    browser.visit(&format!("form/{MODEL}/{id}"))?;
    press(&mut browser, "run_unmatch")?;
    browser.save(OUT, "account_dialog_unmatch")?;
    browser.press("dialog", "run_unmatch", "action", &[])?;
    assert_eq!(rest(&app)?, dec("844800"));
    Ok(())
}

/// What is matched has no button to be a draft again: it is refused as long as the match stands.
#[test]
fn a_matched_payment_is_unmatched_and_corrected_where_it_stands() -> Res<()> {
    let app = office()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let is_matched = field("move_id.credit_match_ids").is_set();
    let id = find(
        &app,
        payment::MODEL,
        field("state").eq("posted").and(is_matched),
    )?;
    let mut browser = Browser::of(&app, clerk)?;
    let place = format!("form/{}/{id}", payment::MODEL);
    browser.visit(&place)?;
    assert!(browser.component("main", "run_reset").is_none());
    press(&mut browser, "run_unmatch")?;
    browser.press("dialog", "run_unmatch", "action", &[])?;
    assert!(!browser.has("dialog"));
    press(&mut browser, "run_reset")?;
    let state = app.run(&Ctx::system(), |tx| tx.text(payment::MODEL, id, "state"))?;
    assert_eq!(state, "draft");
    Ok(())
}

/// One of several goods comes back. A payment asks for nothing but the day and the reason.
#[test]
fn a_part_is_refunded_in_the_dialog() -> Res<()> {
    let app = office()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let id = invoice(&app, "SI/2026/00012")?;
    let mut browser = Browser::of(&app, clerk)?;
    let place = format!("form/{MODEL}/{id}");
    browser.visit(&place)?;
    press(&mut browser, "run_reverse")?;
    let cells = "/answers/rows/0/cells";
    let left = browser.data("dialog", &format!("{cells}/left"));
    assert_eq!(left.as_str(), Some("24"));
    let table = browser.component("dialog", "rows").unwrap();
    let columns = table.get("columns").and_then(Json::as_arr).unwrap();
    let locked = |column: &Json| column.get("readonly").and_then(Json::as_bool);
    assert_eq!(locked(&columns[1]), Some(true), "what is left is a fact");
    browser.save(OUT, "account_dialog_refund")?;
    browser.put("dialog", &format!("{cells}/quantity"), Json::from("25"));
    browser.press("dialog", "run_reverse", "action", &[])?;
    assert!(browser.has("dialog"), "more than there was");
    browser.put("dialog", &format!("{cells}/quantity"), Json::from("6"));
    browser.press("dialog", "run_reverse", "action", &[])?;
    assert!(!browser.has("dialog"));
    let (all, back, paid) = app.run(&Ctx::system(), |tx| {
        let back = tx.links(MODEL, id, "reversal_ids")?[0];
        let state = field("state").eq("posted");
        let paid = tx.find(payment::MODEL, state)?.unwrap();
        let entry = tx.link(payment::MODEL, paid, "move_id")?.unwrap();
        Ok((
            tx.dec(MODEL, id, "total")?,
            tx.dec(MODEL, back, "total")?,
            (paid, entry),
        ))
    })?;
    assert_eq!(back.mul(dec("4"))?, all);
    let (paid, entry) = paid;
    browser.visit(&format!("form/{MODEL}/{entry}"))?;
    press(&mut browser, "run_reverse")?;
    let asked = browser.data("dialog", "/answers").to_string();
    assert!(
        !asked.contains("mode") && !asked.contains("rows"),
        "{asked}"
    );
    browser.press("dialog", "run_reverse", "action", &[])?;
    browser.visit(&format!("form/{}/{paid}", payment::MODEL))?;
    let shown = browser.data("main", "").to_string();
    assert!(shown.contains("되돌림"), "{shown}");
    browser.save(OUT, "account_form_payment_reversed")
}

#[test]
fn the_books_are_no_part_of_the_screen_of_others() -> Res<()> {
    let app = office()?;
    let stranger = user(&app, "stranger", &[app_base::USER])?;
    let mut browser = Browser::of(&app, stranger)?;
    let rail = browser.data("shell", "/rail").to_string();
    assert!(!rail.contains("account."), "{rail}");
    assert!(
        !browser
            .data("main", "/stats")
            .to_string()
            .contains("account.")
    );
    browser.visit("list/account.sale")?;
    assert!(browser.component("main", "table").is_none());
    browser.visit("report/account.income")?;
    assert!(browser.component("main", "table").is_none());
    // The form of a partner is there, without what the partner owes.
    let buyer = find(&app, "res.partner", field("code").eq("DC05"))?;
    browser.visit(&format!("form/res.partner/{buyer}"))?;
    assert!(browser.component("main", "root").is_some());
    assert_eq!(browser.data("main", "/draft/receivable"), Json::Null);
    Ok(())
}

#[test]
fn the_morning_shows_what_is_late() -> Res<()> {
    let app = office()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let browser = Browser::of(&app, clerk)?;
    let late = browser.data("main", "/queues/account.overdue/items");
    let late = late.as_arr().unwrap();
    assert_eq!(late.len(), 3);
    assert_eq!(late[0].str("title")?, "SI/2026/00003");
    assert_eq!(late[0].str("amount")?, "₩572,000");
    // The rail counts the same.
    let rail = browser.data("shell", "/rail").to_string();
    assert!(
        rail.contains(r#""location":"list/account.sale","count":3"#),
        "{rail}"
    );
    let owed = browser.data("main", "/stats/account.receivable");
    assert_eq!(owed.str("value")?, "₩6,047,800");
    browser.save(OUT, "account_home")
}

#[test]
fn the_manager_sets_up_an_account() -> Res<()> {
    let app = office()?;
    let boss = user(&app, "boss", &[MANAGER])?;
    let mut browser = Browser::of(&app, boss)?;
    browser.visit("list/account.account")?;
    press(&mut browser, "new")?;
    for (name, value) in [
        ("code", "6200"),
        ("name", "도서인쇄비"),
        ("type", "expense"),
    ] {
        fill(&mut browser, name, Json::from(value))?;
    }
    press(&mut browser, "save")?;
    let made = find(&app, "account.account", field("code").eq("6200"))?;
    assert!(
        browser
            .location()
            .starts_with(&format!("form/account.account/{made}"))
    );
    let own = find(&app, "account.settings", Domain::All)?;
    browser.visit(&format!("form/account.settings/{own}"))?;
    press(&mut browser, "edit")?;
    fill(&mut browser, "lock_date", Json::from("2026-11-30"))?;
    press(&mut browser, "save")?;
    let closed = app.run(&Ctx::system(), |tx| {
        tx.date("account.settings", own, "lock_date")
    })?;
    assert_eq!(closed, Some(day("2026-11-30")));
    Ok(())
}

fn is_first(browser: &Browser, button: &str) -> bool {
    let found = browser.component("main", button);
    found.is_some_and(|it| it.str("variant").ok() == Some("primary"))
}

/// The words of all notices above the document.
fn notices(browser: &Browser) -> String {
    let names = [
        "warning",
        "warning_1",
        "warning_2",
        "warning_3",
        "warning_4",
    ];
    let found = names
        .iter()
        .filter_map(|name| browser.component("main", name));
    found.map(|it| it.to_string()).collect()
}

/// The second line of an entry has what the first one lacks, until somebody says something else.
#[test]
fn a_new_line_proposes_what_is_missing() -> Res<()> {
    let app = office()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let mut browser = Browser::of(&app, clerk)?;
    let account = |code: &str| find(&app, "account.account", field("code").eq(code));
    let (food, cash, bank) = (account("6030")?, account("1010")?, account("1020")?);
    browser.visit("list/account.move")?;
    press(&mut browser, "new")?;
    let sides = |browser: &Browser, row: usize| {
        ["debit", "credit"]
            .map(|side| words(browser, &format!("/draft/line_ids/{row}/cells/{side}")))
    };
    add_line(&mut browser, "line_ids")?;
    fill_cell(&mut browser, "line_ids", 0, "account_id", record(food))?;
    assert_eq!(sides(&browser, 0), ["0", "0"], "nothing is missing yet");
    fill_cell(&mut browser, "line_ids", 0, "debit", Json::from("42000"))?;
    add_line(&mut browser, "line_ids")?;
    fill_cell(&mut browser, "line_ids", 1, "account_id", record(cash))?;
    assert_eq!(sides(&browser, 1), ["0", "42000"]);
    fill_cell(&mut browser, "line_ids", 1, "credit", Json::from("40000"))?;
    // Another account changes no amount that somebody has written.
    fill_cell(&mut browser, "line_ids", 1, "account_id", record(bank))?;
    assert_eq!(sides(&browser, 1), ["0", "40000"]);
    add_line(&mut browser, "line_ids")?;
    fill_cell(&mut browser, "line_ids", 2, "account_id", record(cash))?;
    assert_eq!(sides(&browser, 2), ["0", "2000"]);
    press(&mut browser, "save")?;
    press(&mut browser, "run_post")?;
    assert_eq!(words(&browser, "/badge/text"), "전기됨");
    Ok(())
}

#[test]
fn an_entry_without_lines_is_a_draft_and_no_more() -> Res<()> {
    let app = office()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let mut browser = Browser::of(&app, clerk)?;
    browser.visit("list/account.move")?;
    press(&mut browser, "new")?;
    press(&mut browser, "save")?;
    assert_eq!(browser.notice(), "저장했습니다.");
    assert!(is_first(&browser, "edit") && !is_first(&browser, "run_post"));
    press(&mut browser, "run_post")?;
    assert_eq!(browser.notice(), "전표에는 줄이 둘 이상 있어야 합니다.");
    assert_eq!(words(&browser, "/badge/text"), "초안");
    let bill = app.run(&Ctx::system(), |tx| {
        let partner = partner(tx, "가온상사")?;
        let items = vec![item("종이", "1", "100")];
        draft(
            tx,
            app_account::entry::Kind::SaleInvoice,
            partner,
            "2026-12-20",
            items,
        )
    })?;
    browser.visit(&format!("form/{MODEL}/{bill}"))?;
    assert!(is_first(&browser, "run_post") && !is_first(&browser, "edit"));
    Ok(())
}

/// Only an invoice or a bill has a due date and is found among the open amounts.
#[test]
fn what_somebody_owes_is_better_written_as_an_invoice() -> Res<()> {
    let app = office()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let mut browser = Browser::of(&app, clerk)?;
    let mut is_told = |partner_code: Option<&str>, account: &str| -> Res<bool> {
        let id = app.run(&Ctx::system(), |tx| {
            let account = tx.find("account.account", field("code").eq(account))?;
            let mut line = vals! { "account_id" => account, "debit" => 100 };
            if let Some(code) = partner_code {
                line.put(
                    "partner_id",
                    tx.find("res.partner", field("code").eq(code))?,
                );
            }
            let lines = vec![Cmd::Create(line)];
            tx.create(MODEL, vals! { "kind" => "entry", "line_ids" => lines })
        })?;
        browser.visit(&format!("form/{MODEL}/{id}"))?;
        Ok(notices(&browser).contains("송장이나 청구서로"))
    };
    assert!(is_told(Some("DC05"), "1110")?);
    assert!(is_told(Some("DC05"), "2010")?);
    assert!(!is_told(Some("DC05"), "6030")?);
    assert!(!is_told(None, "1110")?);
    Ok(())
}

#[test]
fn a_refunded_invoice_says_why_it_stays_posted() -> Res<()> {
    let app = office()?;
    let clerk = user(&app, "clerk", &[USER])?;
    let id = invoice(&app, "SI/2026/00012")?;
    let mut browser = Browser::of(&app, clerk)?;
    let mut look = || -> Res<bool> {
        browser.visit(&format!("form/{MODEL}/{id}"))?;
        Ok(notices(&browser).contains("환불을 초안으로 되돌려 취소"))
    };
    assert!(!look()?);
    app.run(&Ctx::system(), |tx| {
        tx.run_action(MODEL, "reverse", &[id], &vals! {})
    })?;
    assert!(look()?);
    let back = app.run(&Ctx::system(), |tx| tx.links(MODEL, id, "reversal_ids"))?;
    // As the notice says: the match is undone, then the refund goes back to a draft and is cancelled.
    let mut refund = Browser::of(&app, clerk)?;
    refund.visit(&format!("form/{MODEL}/{}", back[0]))?;
    press(&mut refund, "run_unmatch")?;
    refund.press("dialog", "run_unmatch", "action", &[])?;
    app.run(&Ctx::system(), |tx| {
        tx.run_action(MODEL, "reset", &back, &vals! {})?;
        tx.run_action(MODEL, "cancel", &back, &vals! {})
    })?;
    assert!(!look()?);
    Ok(())
}
