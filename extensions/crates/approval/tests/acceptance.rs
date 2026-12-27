use app_account::entry;
use app_base::{currency, demo};
use app_sale::{billing, check, order};
use app_stock::{complete, returns};
use approval::*;
use mbase::{Date, DateTime, Dec, Error, Res};
use mkernel::*;
use mprogram::standard;
use mui::testing::{Browser, open, open_in, user};
use mui::{App, Module, no_screens};
use std::fs;
use std::path::{Path, PathBuf};

const MANAGER: &str = "sales.manager";
const ALL: &str = "sales.all";
const OWN: &str = "sales.own";
const APPROVAL_REQUIRED: &str = "승인이 필요";
const APPROVAL_MEMO: &str = "approval_memo";
const STOCK: &str = "stock.transfer";
const LINE: &str = "sale.order.line";
const INVOICE: &str = "account.move";

struct Fixture {
    app: App,
    a: i64,
    b: i64,
    u: i64,
    product: i64,
    manager: i64,
    seller: i64,
}

#[derive(Debug, PartialEq)]
struct Approval {
    by: Option<i64>,
    at: Option<DateTime>,
    partner: Option<i64>,
    currency: Option<i64>,
    total: Dec,
}

fn modules() -> Vec<Module> {
    let mut result = standard::MODULES.to_vec();
    result.push(MODULE);
    result
}

fn person(app: &App, name: &str, group: &str) -> Res<i64> {
    user(app, name, &[group])
}

fn first(ids: &[i64], what: &str) -> Res<i64> {
    ids.first()
        .copied()
        .ok_or_else(|| Error::Bug(format!("시험 자료가 없습니다: {what}")))
}

fn link(tx: &mut Tx, model: &str, id: i64, name: &str) -> Res<i64> {
    tx.link(model, id, name)?
        .ok_or_else(|| Error::Bug(format!("시험 연결이 없습니다: {model}.{name}")))
}

fn fixture() -> Res<Fixture> {
    let app = open(&modules())?;
    let (a, b, u, product) = app.run(&Ctx::system(), |tx| {
        demo::load(tx)?;
        let a = demo::partner(tx, "DC01")?;
        let b = demo::partner(tx, "DC02")?;
        let u = demo::partner(tx, "DC03")?;
        tx.write(PARTNER, &[a, b], vals! { REQUIRED => true })?;
        Ok((a, b, u, demo::product(tx, "PEN-HB")?))
    })?;
    let manager = person(&app, "approval-manager", MANAGER)?;
    let seller = person(&app, "approval-seller", ALL)?;
    Ok(Fixture {
        app,
        a,
        b,
        u,
        product,
        manager,
        seller,
    })
}

fn item(product: i64, quantity: i64, price: i64) -> Cmd {
    let no_tax: Vec<i64> = Vec::new();
    Cmd::Create(vals! { "product_id" => product, "quantity" => quantity,
    "unit_price" => price, "tax_ids" => no_tax })
}

fn quotation(tx: &mut Tx, partner: i64, product: i64, owner: i64, sent: bool) -> Res<i64> {
    let id = tx.create(
        ORDER,
        vals! {
            "partner_id" => partner, "user_id" => owner, "line_ids" => vec![item(product, 10, 10)],
        },
    )?;
    if sent {
        order::send(tx, id)?;
    }
    assert_eq!(tx.dec(ORDER, id, "total")?, Dec::from(100));
    check::invariants(tx)?;
    Ok(id)
}

fn quote(f: &Fixture, partner: i64, sent: bool) -> Res<i64> {
    f.app.run(&Ctx::user(f.seller), |tx| {
        quotation(tx, partner, f.product, f.seller, sent)
    })
}

fn read_approval(tx: &mut Tx, id: i64) -> Res<Approval> {
    Ok(Approval {
        by: tx.link(ORDER, id, APPROVED_BY)?,
        at: tx.datetime(ORDER, id, APPROVED_AT)?,
        partner: tx.link(ORDER, id, APPROVED_PARTNER)?,
        currency: tx.link(ORDER, id, APPROVED_CURRENCY)?,
        total: tx.dec(ORDER, id, APPROVED_TOTAL)?,
    })
}

fn empty_approval() -> Approval {
    Approval {
        by: None,
        at: None,
        partner: None,
        currency: None,
        total: Dec::ZERO,
    }
}

fn approval_values(tx: &mut Tx, id: i64, manager: i64) -> Res<Vals> {
    Ok(vals! {
        APPROVED_BY => manager, APPROVED_AT => tx.now(),
        APPROVED_PARTNER => link(tx, ORDER, id, "commercial_id")?,
        APPROVED_CURRENCY => link(tx, ORDER, id, "currency_id")?,
        APPROVED_TOTAL => tx.dec(ORDER, id, "total")?,
    })
}

// Install an existing approval as test data so guard, upgrade and clearing tests can fail independently
// of the approval action. Cases 03 and 11 exercise creation through the action itself.
fn seed_approval(app: &App, id: i64, manager: i64) -> Res<Approval> {
    app.run(&Ctx::system(), |tx| {
        let values = approval_values(tx, id, manager)?;
        tx.write(ORDER, &[id], values)?;
        check::invariants(tx)?;
        read_approval(tx, id)
    })
}

fn press(tx: &mut Tx, id: i64, action: &str) -> Res<Outcome> {
    tx.run_action(ORDER, action, &[id], &vals! {})
}

fn approve(app: &App, id: i64, manager: i64) -> Res<()> {
    let mut page = order_form(app, manager, id)?;
    page.press("main", "run_review_approval", "action", &[])?;
    page.press("dialog", "run_approve", "action", &[])?;
    assert!(!page.has("dialog"), "{:?}", page.data("dialog", "/notice"));
    app.run(&Ctx::system(), check::invariants)
}

fn snapshot(app: &App) -> Res<String> {
    app.run(&Ctx::system(), |tx| tx.dump())
}

fn unchanged(app: &App, before: &str) -> Res<()> {
    app.run(&Ctx::system(), |tx| {
        assert!(tx.dump()? == before, "거절 전후 저장 자료가 다릅니다");
        check::invariants(tx)
    })
}

fn refused<T: std::fmt::Debug>(
    app: &App,
    before: &str,
    result: Res<T>,
    access: bool,
    words: &str,
) -> Res<()> {
    let message = match result {
        Err(Error::Access(message)) if access => message,
        Err(Error::Invalid(message)) if !access => message,
        other => return Err(Error::Bug(format!("예상한 거절이 아닙니다: {other:?}"))),
    };
    assert!(message.contains(words), "{message}");
    unchanged(app, before)
}

fn reject_confirm(app: &App, id: i64, seller: i64) -> Res<()> {
    let before = snapshot(app)?;
    let result = app.run(&Ctx::user(seller), |tx| order::confirm(tx, id));
    refused(app, &before, result, false, APPROVAL_REQUIRED)
}

fn order_form(app: &App, user: i64, id: i64) -> Res<Browser<'_>> {
    let mut page = Browser::of(app, user)?;
    page.visit(&format!("form/sale.order/{id}"))?;
    Ok(page)
}

fn confirmed(tx: &mut Tx, id: i64, quantities: &[i64]) -> Res<()> {
    assert_eq!(tx.text(ORDER, id, "state")?, "confirmed");
    assert!(tx.date(ORDER, id, "confirmed_on")?.is_some());
    let outgoing = tx.links(ORDER, id, "transfer_ids")?;
    assert_eq!(outgoing.len(), 1, "출고 계획은 한 번이어야 합니다");
    let transfer = first(&outgoing, "출고")?;
    assert_eq!(tx.text(STOCK, transfer, "kind")?, "out");
    assert_eq!(tx.link(STOCK, transfer, "sale_id")?, Some(id));
    assert_eq!(
        tx.link(STOCK, transfer, "partner_id")?,
        tx.link(ORDER, id, "delivery_partner_id")?
    );
    let mut actual = Vec::new();
    for movement in tx.links(STOCK, transfer, "move_ids")? {
        actual.push(tx.dec("stock.move", movement, "needed")?);
    }
    let mut wanted: Vec<Dec> = quantities
        .iter()
        .map(|quantity| Dec::from_int(*quantity))
        .collect::<Res<Vec<Dec>>>()?;
    wanted.sort();
    actual.sort();
    assert_eq!(actual, wanted);
    assert!(tx.links(ORDER, id, "item_ids")?.is_empty());
    check::invariants(tx)
}

fn confirm_preserving(f: &Fixture, id: i64, saved: &Approval, quantities: &[i64]) -> Res<()> {
    f.app
        .run(&Ctx::user(f.seller), |tx| order::confirm(tx, id))?;
    f.app.run(&Ctx::system(), |tx| {
        assert_eq!(&read_approval(tx, id)?, saved);
        confirmed(tx, id, quantities)
    })
}

fn edit_line(f: &Fixture, id: i64, vals: Vals, total: i64) -> Res<()> {
    f.app.run(&Ctx::user(f.seller), |tx| {
        let line = first(&tx.links(ORDER, id, "line_ids")?, "품목")?;
        tx.write(LINE, &[line], vals)?;
        assert_eq!(tx.dec(ORDER, id, "total")?, Dec::from_int(total)?);
        check::invariants(tx)
    })
}

fn approve_fixture(f: &Fixture) -> Res<(i64, Approval)> {
    let id = quote(f, f.a, false)?;
    Ok((id, seed_approval(&f.app, id, f.manager)?))
}

#[test]
fn case_02_only_partner_editors_can_set_the_flag() -> Res<()> {
    let f = fixture()?;
    let reader = person(&f.app, "partner-reader", "base.user")?;
    for actor in [f.seller, reader] {
        let mut page = Browser::of(&f.app, actor)?;
        page.visit(&format!("form/res.partner/{}", f.a))?;
        assert!(page.component("main", "edit").is_none());
        let before = snapshot(&f.app)?;
        let result = f.app.run(&Ctx::user(actor), |tx| {
            let seen = tx.int(PARTNER, f.a, "write_seq")?;
            tx.save(PARTNER, Some(f.a), seen, vals! { REQUIRED => false })
        });
        refused(&f.app, &before, result, true, "거래처")?;
    }
    Ok(())
}

#[test]
fn case_03_manager_approves_draft_and_sent_from_the_form() -> Res<()> {
    let f = fixture()?;
    for sent in [false, true] {
        let id = quote(&f, f.a, sent)?;
        f.app.run(&Ctx::user(f.seller), |tx| {
            let yesterday = tx.today().add_days(-1)?;
            tx.set(ORDER, id, "date", yesterday)?;
            check::invariants(tx)
        })?;
        let mut page = order_form(&f.app, f.manager, id)?;
        let now = f.app.run(&Ctx::system(), |tx| Ok(tx.now()))?;
        let before = snapshot(&f.app)?;
        page.press("main", "run_review_approval", "action", &[])?;
        assert!(page.has("dialog"));
        assert_eq!(
            page.data("dialog", "/answers/quote_review/0/cells/total")
                .as_str(),
            Some("₩100")
        );
        unchanged(&f.app, &before)?;
        page.press("dialog", "run_approve", "action", &[])?;
        assert!(!page.has("dialog"), "{:?}", page.data("dialog", "/notice"));
        page.visit(&format!("form/sale.order/{id}"))?;
        f.app.run(&Ctx::system(), |tx| {
            let expected = Approval {
                by: Some(f.manager),
                at: Some(now),
                partner: Some(f.a),
                currency: tx.link(ORDER, id, "currency_id")?,
                total: Dec::from(100),
            };
            assert_eq!(read_approval(tx, id)?, expected);
            assert_eq!(
                tx.text(ORDER, id, "state")?,
                if sent { "sent" } else { "draft" }
            );
            assert!(tx.links(ORDER, id, "transfer_ids")?.is_empty());
            assert!(tx.links(ORDER, id, "item_ids")?.is_empty());
            check::invariants(tx)
        })?;
    }
    Ok(())
}

#[test]
fn case_04_non_managers_cannot_approve() -> Res<()> {
    let f = fixture()?;
    let own = person(&f.app, "own-seller", OWN)?;
    let id = f.app.run(&Ctx::user(own), |tx| {
        quotation(tx, f.a, f.product, own, false)
    })?;
    for actor in [own, f.seller] {
        let page = order_form(&f.app, actor, id)?;
        let before = snapshot(&f.app)?;
        let result = f.app.run(&Ctx::user(actor), |tx| press(tx, id, APPROVE));
        refused(&f.app, &before, result, true, "승인")?;
        assert!(page.component("main", "run_review_approval").is_none());
    }
    Ok(())
}

#[test]
fn case_05_form_save_cannot_inject_or_replace_approval() -> Res<()> {
    let f = fixture()?;
    let (id, _) = approve_fixture(&f)?;
    let before = snapshot(&f.app)?;
    for existing in [None, Some(id)] {
        let result = f.app.run(&Ctx::user(f.seller), |tx| {
            let seen = if let Some(order) = existing {
                tx.int(ORDER, order, "write_seq")?
            } else {
                0
            };
            let vals = approval_values(tx, id, f.seller)?.set("partner_id", f.a);
            tx.save(ORDER, existing, seen, vals)
        });
        refused(&f.app, &before, result, true, "고칠 수 없")?;
    }
    Ok(())
}

#[test]
fn case_06_confirm_button_shows_the_approval_error() -> Res<()> {
    let f = fixture()?;
    for sent in [false, true] {
        let id = quote(&f, f.a, sent)?;
        let mut page = order_form(&f.app, f.seller, id)?;
        let before = snapshot(&f.app)?;
        page.press("main", "run_confirm", "action", &[])?;
        assert!(
            page.notice().contains(APPROVAL_REQUIRED),
            "{}",
            page.notice()
        );
        unchanged(&f.app, &before)?;
    }
    Ok(())
}

#[test]
fn case_07_direct_confirm_refuses_unapproved_draft_and_sent() -> Res<()> {
    let f = fixture()?;
    for sent in [false, true] {
        reject_confirm(&f.app, quote(&f, f.a, sent)?, f.seller)?;
    }
    Ok(())
}

#[test]
fn case_09_direct_confirm_keeps_draft_and_sent_approvals() -> Res<()> {
    let f = fixture()?;
    for sent in [false, true] {
        let id = quote(&f, f.a, sent)?;
        let saved = seed_approval(&f.app, id, f.manager)?;
        confirm_preserving(&f, id, &saved, &[10])?;
    }
    Ok(())
}

#[test]
fn case_10_normal_orders_confirm_both_ways() -> Res<()> {
    let f = fixture()?;
    let button = quote(&f, f.u, false)?;
    let direct = quote(&f, f.u, false)?;
    let mut page = order_form(&f.app, f.seller, button)?;
    page.press("main", "run_confirm", "action", &[])?;
    f.app.run(&Ctx::system(), |tx| {
        assert_eq!(read_approval(tx, button)?, empty_approval());
        confirmed(tx, button, &[10])
    })?;
    confirm_preserving(&f, direct, &empty_approval(), &[10])
}

#[test]
fn case_11_increase_requires_reapproval_and_keeps_history() -> Res<()> {
    let f = fixture()?;
    let (id, _) = approve_fixture(&f)?;
    let other = person(&f.app, "second-manager", MANAGER)?;
    edit_line(&f, id, vals! { "quantity" => 11 }, 110)?;
    reject_confirm(&f.app, id, f.seller)?;
    approve(&f.app, id, other)?;
    let saved = f.app.run(&Ctx::system(), |tx| {
        let current = read_approval(tx, id)?;
        assert_eq!(current.by, Some(other));
        assert_eq!(current.at, Some(tx.now()));
        assert_eq!(current.total, Dec::from(110));
        assert!(tx.history(ORDER, id)?.iter().any(|log| {
            log.changes
                .iter()
                .any(|change| change.label == "승인 합계" && change.old.contains("100"))
                && log
                    .changes
                    .iter()
                    .any(|change| change.label == "승인자" && change.old == "approval-manager")
        }));
        Ok(current)
    })?;
    confirm_preserving(&f, id, &saved, &[11])
}

#[test]
fn case_12_lower_total_keeps_approval() -> Res<()> {
    let f = fixture()?;
    let (id, saved) = approve_fixture(&f)?;
    edit_line(&f, id, vals! { "quantity" => 9 }, 90)?;
    confirm_preserving(&f, id, &saved, &[9])
}

#[test]
fn case_13_equal_total_keeps_approval() -> Res<()> {
    let f = fixture()?;
    let (id, saved) = approve_fixture(&f)?;
    edit_line(&f, id, vals! { "quantity" => 5, "unit_price" => 20 }, 100)?;
    confirm_preserving(&f, id, &saved, &[5])
}

fn another_line(f: &Fixture, id: i64, shrink: bool, total: i64) -> Res<()> {
    f.app.run(&Ctx::user(f.seller), |tx| {
        let second = demo::product(tx, "PAP-A4-75")?;
        let mut changes = vec![item(second, 1, 10)];
        if shrink {
            let line = first(&tx.links(ORDER, id, "line_ids")?, "원래 품목")?;
            changes.push(Cmd::Update(line, vals! { "quantity" => 9 }));
        }
        tx.set(ORDER, id, "line_ids", changes)?;
        assert_eq!(tx.links(ORDER, id, "line_ids")?.len(), 2);
        assert_eq!(tx.dec(ORDER, id, "total")?, Dec::from_int(total)?);
        check::invariants(tx)
    })
}

#[test]
fn case_14_added_line_above_limit_is_rejected() -> Res<()> {
    let f = fixture()?;
    let (id, _) = approve_fixture(&f)?;
    another_line(&f, id, false, 110)?;
    reject_confirm(&f.app, id, f.seller)
}

#[test]
fn case_15_added_line_at_limit_is_accepted() -> Res<()> {
    let f = fixture()?;
    let (id, saved) = approve_fixture(&f)?;
    another_line(&f, id, true, 100)?;
    confirm_preserving(&f, id, &saved, &[9, 1])
}

#[test]
fn case_16_tax_increase_is_included_in_the_limit() -> Res<()> {
    let f = fixture()?;
    let (id, _) = approve_fixture(&f)?;
    let tax = f
        .app
        .run(&Ctx::system(), |tx| tx.xid("account.tax/sale_standard"))?;
    edit_line(&f, id, vals! { "tax_ids" => vec![tax] }, 110)?;
    reject_confirm(&f.app, id, f.seller)
}

#[test]
fn case_17_price_increase_is_included_in_the_limit() -> Res<()> {
    let f = fixture()?;
    let (id, _) = approve_fixture(&f)?;
    edit_line(&f, id, vals! { "unit_price" => 11 }, 110)?;
    reject_confirm(&f.app, id, f.seller)
}

#[test]
fn case_18_discount_changes_work_in_both_directions() -> Res<()> {
    let f = fixture()?;
    for final_discount in [10, 0] {
        let id = quote(&f, f.a, false)?;
        edit_line(
            &f,
            id,
            vals! { "unit_price" => 11, "discount" => Dec::parse("9.090909")? },
            100,
        )?;
        let saved = seed_approval(&f.app, id, f.manager)?;
        if final_discount == 10 {
            edit_line(&f, id, vals! { "discount" => Dec::parse("18.181818")? }, 90)?;
            confirm_preserving(&f, id, &saved, &[10])?;
        } else {
            edit_line(&f, id, vals! { "discount" => 0 }, 110)?;
            reject_confirm(&f.app, id, f.seller)?;
        }
    }
    Ok(())
}

fn foreign_list(tx: &mut Tx, date: Date) -> Res<(i64, i64, i64)> {
    let foreign = tx.xid("base.currency/USD")?;
    let company = tx
        .company()
        .ok_or_else(|| Error::Bug("시험 회사가 없습니다".to_string()))?;
    tx.set("res.currency", foreign, "active", true)?;
    let rate = tx.create(
        "res.currency.rate",
        vals! {
            "currency_id" => foreign, "company_id" => company, "date" => date,
            "units" => 1, "value" => 2,
        },
    )?;
    let list = tx.create(
        "product.pricelist",
        vals! { "name" => "승인 시험 USD", "currency_id" => foreign },
    )?;
    Ok((foreign, list, rate))
}

fn switch_currency(f: &Fixture, id: i64) -> Res<(i64, i64, Dec)> {
    f.app.run(&Ctx::system(), |tx| {
        let date = tx
            .date(ORDER, id, "date")?
            .ok_or_else(|| Error::Bug("견적일이 없습니다".to_string()))?;
        let (foreign, list, rate) = foreign_list(tx, date)?;
        tx.set(ORDER, id, "pricelist_id", list)?;
        let line = first(&tx.links(ORDER, id, "line_ids")?, "외화 품목")?;
        tx.set(LINE, line, "unit_price", 5)?;
        assert_eq!(tx.link(ORDER, id, "currency_id")?, Some(foreign));
        let total = tx.dec(ORDER, id, "total")?;
        assert_eq!(total, Dec::from(50));
        check::invariants(tx)?;
        Ok((foreign, rate, total))
    })
}

#[test]
fn case_19_currency_change_refuses_even_at_the_same_converted_amount() -> Res<()> {
    let f = fixture()?;
    let (id, saved) = approve_fixture(&f)?;
    let (foreign, _, total) = switch_currency(&f, id)?;
    f.app.run(&Ctx::system(), |tx| {
        let original = saved
            .currency
            .ok_or_else(|| Error::Bug("승인 통화가 없습니다".to_string()))?;
        let date = tx
            .date(ORDER, id, "date")?
            .ok_or_else(|| Error::Bug("견적일이 없습니다".to_string()))?;
        assert_ne!(foreign, original);
        assert_eq!(
            currency::convert(tx, total, foreign, original, date)?,
            saved.total
        );
        Ok(())
    })?;
    reject_confirm(&f.app, id, f.seller)
}

#[test]
fn case_20_exchange_rate_change_keeps_order_currency_approval() -> Res<()> {
    let f = fixture()?;
    let id = quote(&f, f.a, false)?;
    let (foreign, rate, _) = switch_currency(&f, id)?;
    edit_line(&f, id, vals! { "unit_price" => 10 }, 100)?;
    let saved = seed_approval(&f.app, id, f.manager)?;
    f.app.run(&Ctx::system(), |tx| {
        let date = tx
            .date(ORDER, id, "date")?
            .ok_or_else(|| Error::Bug("견적일이 없습니다".to_string()))?;
        let home = currency::of_company(tx)?;
        let was = currency::convert(tx, saved.total, foreign, home, date)?;
        tx.set("res.currency.rate", rate, "value", 3)?;
        assert_ne!(
            currency::convert(tx, saved.total, foreign, home, date)?,
            was
        );
        assert_eq!(tx.link(ORDER, id, "currency_id")?, Some(foreign));
        assert_eq!(tx.dec(ORDER, id, "total")?, saved.total);
        check::invariants(tx)
    })?;
    confirm_preserving(&f, id, &saved, &[10])
}

fn address(f: &Fixture, parent: i64, name: &str) -> Res<i64> {
    f.app.run(&Ctx::user(f.manager), |tx| {
        tx.create(
            PARTNER,
            vals! { "name" => name, "parent_id" => parent, "type" => "contact" },
        )
    })
}

fn change_partner(f: &Fixture, id: i64, partner: i64, parent: i64) -> Res<()> {
    f.app.run(&Ctx::user(f.seller), |tx| {
        tx.set(ORDER, id, "partner_id", partner)?;
        let line = first(&tx.links(ORDER, id, "line_ids")?, "품목")?;
        let no_tax: Vec<i64> = Vec::new();
        tx.set(LINE, line, "tax_ids", no_tax)?;
        assert_eq!(tx.link(ORDER, id, "commercial_id")?, Some(parent));
        assert_eq!(tx.dec(ORDER, id, "total")?, Dec::from(100));
        check::invariants(tx)
    })
}

#[test]
fn case_21_different_representative_requires_new_approval() -> Res<()> {
    let f = fixture()?;
    let contact = address(&f, f.b, "다른 거래처의 담당자")?;
    for partner in [f.b, contact] {
        let (id, _) = approve_fixture(&f)?;
        change_partner(&f, id, partner, f.b)?;
        reject_confirm(&f.app, id, f.seller)?;
    }
    Ok(())
}

#[test]
fn case_22_same_representative_and_delivery_address_changes_are_allowed() -> Res<()> {
    let f = fixture()?;
    let old = address(&f, f.a, "첫 주소")?;
    let new = address(&f, f.a, "둘째 주소")?;
    for change_customer in [true, false] {
        let id = quote(&f, old, false)?;
        let saved = seed_approval(&f.app, id, f.manager)?;
        if change_customer {
            change_partner(&f, id, new, f.a)?;
        }
        f.app.run(&Ctx::user(f.seller), |tx| {
            tx.set(ORDER, id, "delivery_partner_id", new)?;
            assert_eq!(tx.link(ORDER, id, "commercial_id")?, Some(f.a));
            assert_eq!(tx.link(ORDER, id, "currency_id")?, saved.currency);
            assert_eq!(tx.dec(ORDER, id, "total")?, saved.total);
            check::invariants(tx)
        })?;
        confirm_preserving(&f, id, &saved, &[10])?;
    }
    Ok(())
}

#[test]
fn case_23_representative_flag_is_checked_at_confirmation() -> Res<()> {
    let f = fixture()?;
    let first_order = quote(&f, f.a, false)?;
    let second_order = quote(&f, f.u, false)?;
    let contact = address(&f, f.a, "승인이 필요한 담당자")?;
    change_partner(&f, first_order, f.u, f.u)?;
    change_partner(&f, second_order, contact, f.a)?;
    confirm_preserving(&f, first_order, &empty_approval(), &[10])?;
    reject_confirm(&f.app, second_order, f.seller)
}

#[test]
fn case_24_cancelling_clears_approval_but_keeps_history() -> Res<()> {
    let f = fixture()?;
    for was_confirmed in [true, false] {
        let (id, saved) = approve_fixture(&f)?;
        if was_confirmed {
            confirm_preserving(&f, id, &saved, &[10])?;
        }
        let old_delivery = f.app.run(&Ctx::system(), |tx| {
            Ok(tx.links(ORDER, id, "transfer_ids")?.first().copied())
        })?;
        f.app.run(&Ctx::user(f.seller), |tx| {
            order::cancel(tx, id)?;
            check::invariants(tx)
        })?;
        f.app.run(&Ctx::system(), |tx| {
            assert_eq!(read_approval(tx, id)?, empty_approval());
            assert!(
                tx.history(ORDER, id)?
                    .iter()
                    .any(|log| log.changes.iter().any(|change| {
                        change.label == "승인자"
                            && change.old == "approval-manager"
                            && change.new.is_empty()
                    }))
            );
            if let Some(delivery) = old_delivery {
                assert_eq!(tx.text(STOCK, delivery, "state")?, "cancelled");
            }
            Ok(())
        })?;
        f.app.run(&Ctx::user(f.seller), |tx| {
            order::reset(tx, id)?;
            assert_eq!(tx.date(ORDER, id, "confirmed_on")?, None);
            check::invariants(tx)
        })?;
        reject_confirm(&f.app, id, f.seller)?;
        approve(&f.app, id, f.manager)?;
        f.app
            .run(&Ctx::user(f.seller), |tx| order::confirm(tx, id))?;
        f.app.run(&Ctx::system(), |tx| {
            assert_eq!(tx.text(ORDER, id, "state")?, "confirmed");
            assert_eq!(
                tx.count(
                    STOCK,
                    field("sale_id").eq(id).and(field("state").ne("cancelled"))
                )?,
                1
            );
            check::invariants(tx)
        })?;
    }
    Ok(())
}

#[test]
fn case_25_copy_does_not_carry_approval() -> Res<()> {
    let f = fixture()?;
    for was_confirmed in [false, true] {
        let (id, saved) = approve_fixture(&f)?;
        if was_confirmed {
            confirm_preserving(&f, id, &saved, &[10])?;
        }
        let copy = f.app.run(&Ctx::user(f.seller), |tx| {
            let copy = tx.copy(ORDER, id, vals! {})?;
            assert_eq!(tx.text(ORDER, copy, "state")?, "draft");
            assert_eq!(read_approval(tx, copy)?, empty_approval());
            assert_eq!(read_approval(tx, id)?, saved);
            check::invariants(tx)?;
            Ok(copy)
        })?;
        reject_confirm(&f.app, copy, f.seller)?;
    }
    Ok(())
}

#[test]
fn case_29_confirms_as_one_transaction_in_every_rejection_position() -> Res<()> {
    // 3 is the all-eligible control. Other positions contain one unapproved order.
    for rejection_position in [3, 0, 1, 2] {
        let f = fixture()?;
        let (approved, _) = approve_fixture(&f)?;
        let ordinary = quote(&f, f.u, false)?;
        let refused_order = quote(&f, f.a, false)?;
        let ids = match rejection_position {
            0 => vec![refused_order, approved, ordinary],
            1 => vec![approved, refused_order, ordinary],
            2 => vec![approved, ordinary, refused_order],
            _ => vec![approved, ordinary],
        };
        let before = snapshot(&f.app)?;
        let result = f.app.run(&Ctx::user(f.seller), |tx| {
            for id in &ids {
                order::confirm(tx, *id)?;
            }
            check::invariants(tx)
        });
        if rejection_position == 3 {
            result?;
            f.app.run(&Ctx::system(), |tx| {
                for id in &ids {
                    confirmed(tx, *id, &[10])?;
                }
                Ok(())
            })?;
        } else {
            refused(&f.app, &before, result, false, APPROVAL_REQUIRED)?;
        }
    }
    Ok(())
}

fn folder(case: &str) -> Res<PathBuf> {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("approval-{case}-{}", std::process::id()));
    if path.exists() {
        fs::remove_dir_all(&path)?;
    }
    Ok(path)
}

fn files(folder: &Path) -> Res<Vec<(PathBuf, Vec<u8>)>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        out.push((PathBuf::from(entry.file_name()), fs::read(entry.path())?));
    }
    out.sort();
    Ok(out)
}

fn copy_folder(from: &Path, to: &Path) -> Res<()> {
    fs::create_dir_all(to)?;
    for (name, bytes) in files(from)? {
        fs::write(to.join(name), bytes)?;
    }
    Ok(())
}

fn shipping(tx: &mut Tx, id: i64) -> Res<i64> {
    first(
        &tx.search(
            STOCK,
            field("sale_id")
                .eq(id)
                .and(field("state").not_in(["done", "cancelled"])),
        )?,
        "열린 출고",
    )
}

fn bill(tx: &mut Tx, order: i64, kind: &str) -> Res<i64> {
    let due = billing::due(tx, order)?;
    let docs = billing::create(tx, &[due])?;
    assert_eq!(docs.len(), 1);
    let id = first(&docs, "송장 또는 환불")?;
    assert_eq!(tx.text(INVOICE, id, "kind")?, kind);
    entry::post(tx, &docs)?;
    assert_eq!(tx.text(INVOICE, id, "state")?, "posted");
    check::invariants(tx)?;
    Ok(id)
}

fn old_order(tx: &mut Tx) -> Res<(i64, i64, i64)> {
    let partner = demo::partner(tx, "DC01")?;
    let product = demo::product(tx, "PEN-HB")?;
    let seller = demo::user(tx, "sales")?;
    let order = quotation(tx, partner, product, seller, false)?;
    order::confirm(tx, order)?;
    let transfer = shipping(tx, order)?;
    let mut plan = complete::planned(tx, transfer)?;
    let line = plan
        .first_mut()
        .ok_or_else(|| Error::Bug("출고 품목이 없습니다".to_string()))?;
    line.quantity = Dec::from(5);
    let today = tx.today();
    let rest = complete::complete_with(tx, transfer, &plan, complete::Rest::Later, today)?;
    assert!(rest.is_some());
    check::invariants(tx)?;
    let invoice = bill(tx, order, "sale_invoice")?;
    Ok((partner, order, invoice))
}

#[test]
fn case_26_already_confirmed_order_keeps_its_next_steps() -> Res<()> {
    let original = folder("26-original")?;
    let data = folder("26-copy")?;
    let base = open_in(standard::MODULES, &original)?;
    base.run(&Ctx::system(), standard::load_demo)?;
    let (partner, id, original_bill) = base.run(&Ctx::system(), old_order)?;
    let original_date = base.run(&Ctx::system(), |tx| tx.date(ORDER, id, "confirmed_on"))?;
    drop(base);
    copy_folder(&original, &data)?;
    let next = open_in(&modules(), &data)?;
    next.run(&Ctx::system(), |tx| {
        tx.set(PARTNER, partner, REQUIRED, true)?;
        assert_eq!(tx.date(ORDER, id, "confirmed_on")?, original_date);
        assert_eq!(read_approval(tx, id)?, empty_approval());
        let transfer = shipping(tx, id)?;
        let today = tx.today();
        complete::complete(tx, transfer, today)?;
        check::invariants(tx)?;
        assert_eq!(tx.text(STOCK, transfer, "state")?, "done");
        let second_bill = bill(tx, id, "sale_invoice")?;
        let movement = first(&tx.links(STOCK, transfer, "move_ids")?, "완료한 품목")?;
        let returned = returns::create(tx, transfer, &[(movement, Dec::ONE)])?;
        complete::complete(tx, returned, today)?;
        check::invariants(tx)?;
        let refund = bill(tx, id, "sale_refund")?;
        let linked = tx.search(INVOICE, field("sale_order_ids").eq(id))?;
        assert_eq!(linked.len(), 3);
        for expected in [original_bill, second_bill, refund] {
            assert!(linked.contains(&expected));
        }
        assert_eq!(tx.date(ORDER, id, "confirmed_on")?, original_date);
        assert_eq!(read_approval(tx, id)?, empty_approval());
        check::invariants(tx)
    })
}

#[test]
fn case_30_base_data_opens_and_existing_quotations_still_confirm() -> Res<()> {
    let original = folder("30-original")?;
    let data = folder("30-copy")?;
    let base = open_in(standard::MODULES, &original)?;
    base.run(&Ctx::system(), standard::load_demo)?;
    let seller = person(&base, "old-seller", ALL)?;
    let (partner, old, invoice) = base.run(&Ctx::system(), old_order)?;
    let (quote_id, stock, date) = base.run(&Ctx::user(seller), |tx| {
        let product = demo::product(tx, "PEN-HB")?;
        let id = quotation(tx, partner, product, seller, false)?;
        Ok((
            id,
            tx.links(ORDER, old, "transfer_ids")?,
            tx.date(ORDER, old, "confirmed_on")?,
        ))
    })?;
    drop(base);
    copy_folder(&original, &data)?;
    let app = open_in(&modules(), &data)?;
    app.run(&Ctx::system(), |tx| {
        assert_eq!(tx.link(ORDER, old, "partner_id")?, Some(partner));
        assert_eq!(tx.links(ORDER, old, "transfer_ids")?, stock);
        assert!(
            tx.search(INVOICE, field("sale_order_ids").eq(old))?
                .contains(&invoice)
        );
        assert_eq!(tx.date(ORDER, old, "confirmed_on")?, date);
        assert_eq!(tx.dec(ORDER, old, "total")?, Dec::from(100));
        assert_eq!(tx.dec(ORDER, quote_id, "total")?, Dec::from(100));
        assert!(!tx.flag(PARTNER, partner, REQUIRED)?);
        assert_eq!(read_approval(tx, old)?, empty_approval());
        assert_eq!(read_approval(tx, quote_id)?, empty_approval());
        check::invariants(tx)
    })?;
    app.run(&Ctx::user(seller), |tx| order::confirm(tx, quote_id))?;
    app.run(&Ctx::system(), |tx| confirmed(tx, quote_id, &[10]))
}

fn memo(builder: &mut Builder) -> Res<()> {
    builder
        .extend(ORDER)
        .field(APPROVAL_MEMO, text("승인 메모"))
        .done()
}

fn v2() -> Vec<Module> {
    let mut result = modules();
    result.push(Module {
        models: memo,
        screens: no_screens,
        admin: no_screens,
    });
    result
}

fn disk_quote(app: &App, seller: i64, partner: i64) -> Res<i64> {
    app.run(&Ctx::user(seller), |tx| {
        let product = demo::product(tx, "PEN-HB")?;
        quotation(tx, partner, product, seller, false)
    })
}

#[test]
fn case_31_v2_adds_an_optional_memo_under_order_permissions() -> Res<()> {
    let data = folder("31")?;
    let old = open_in(&modules(), &data)?;
    old.run(&Ctx::system(), standard::load_demo)?;
    let actor = person(&old, "upgrade-seller", ALL)?;
    let manager = person(&old, "upgrade-manager", MANAGER)?;
    let reader = person(&old, "upgrade-reader", "account.reader")?;
    let (partner, confirmed_order, old_bill) = old.run(&Ctx::system(), old_order)?;
    let confirmed_approval = seed_approval(&old, confirmed_order, manager)?;
    old.run(&Ctx::system(), |tx| {
        tx.set(PARTNER, partner, REQUIRED, true)
    })?;
    let approved = disk_quote(&old, actor, partner)?;
    let unapproved = disk_quote(&old, actor, partner)?;
    let saved = seed_approval(&old, approved, manager)?;
    let stock = old.run(&Ctx::system(), |tx| {
        tx.links(ORDER, confirmed_order, "transfer_ids")
    })?;
    drop(old);
    drop(open_in(&v2(), &data)?);
    let app = open_in(&v2(), &data)?;
    app.run(&Ctx::system(), |tx| {
        assert!(tx.flag(PARTNER, partner, REQUIRED)?);
        assert_eq!(tx.links(ORDER, confirmed_order, "transfer_ids")?, stock);
        assert!(
            tx.search(INVOICE, field("sale_order_ids").eq(confirmed_order))?
                .contains(&old_bill)
        );
        for id in [confirmed_order, approved, unapproved] {
            assert_eq!(tx.text(ORDER, id, APPROVAL_MEMO)?, "");
        }
        assert_eq!(read_approval(tx, confirmed_order)?, confirmed_approval);
        assert_eq!(read_approval(tx, approved)?, saved);
        assert_eq!(read_approval(tx, unapproved)?, empty_approval());
        check::invariants(tx)
    })?;
    app.run(&Ctx::user(actor), |tx| {
        let seen = tx.int(ORDER, confirmed_order, "write_seq")?;
        tx.save(
            ORDER,
            Some(confirmed_order),
            seen,
            vals! { APPROVAL_MEMO => "기존 거래 확인" },
        )?;
        check::invariants(tx)
    })?;
    app.run(&Ctx::user(reader), |tx| {
        assert_eq!(
            tx.text(ORDER, confirmed_order, APPROVAL_MEMO)?,
            "기존 거래 확인"
        );
        Ok(())
    })?;
    let before = snapshot(&app)?;
    let result = app.run(&Ctx::user(reader), |tx| {
        let seen = tx.int(ORDER, confirmed_order, "write_seq")?;
        tx.save(
            ORDER,
            Some(confirmed_order),
            seen,
            vals! { APPROVAL_MEMO => "바꾼 메모" },
        )
    });
    refused(&app, &before, result, true, "판매 주문")?;
    app.run(&Ctx::user(actor), |tx| order::confirm(tx, approved))?;
    app.run(&Ctx::system(), |tx| {
        assert_eq!(read_approval(tx, approved)?, saved);
        confirmed(tx, approved, &[10])
    })?;
    reject_confirm(&app, unapproved, actor)
}

#[test]
fn case_32_removing_module_refuses_without_changing_files() -> Res<()> {
    let data = folder("32")?;
    let app = open_in(&modules(), &data)?;
    app.run(&Ctx::system(), standard::load_demo)?;
    let actor = person(&app, "removal-seller", ALL)?;
    let manager = person(&app, "removal-manager", MANAGER)?;
    let partner = app.run(&Ctx::system(), |tx| {
        let partner = demo::partner(tx, "DC01")?;
        tx.set(PARTNER, partner, REQUIRED, true)?;
        Ok(partner)
    })?;
    let id = disk_quote(&app, actor, partner)?;
    let saved = seed_approval(&app, id, manager)?;
    drop(app);
    let before = files(&data)?;
    match open_in(standard::MODULES, &data) {
        Err(Error::Storage(why)) => {
            assert!(why.contains(REQUIRED) || why.contains(APPROVED_BY), "{why}")
        }
        Err(other) => return Err(other),
        Ok(_) => {
            return Err(Error::Bug(
                "저장값이 있는데 모듈 제거가 허용되었습니다".to_string(),
            ));
        }
    }
    assert!(
        before == files(&data)?,
        "모듈 제거 시도 뒤 파일이 바뀌었습니다"
    );
    let restored = open_in(&modules(), &data)?;
    restored.run(&Ctx::system(), |tx| {
        assert_eq!(read_approval(tx, id)?, saved);
        check::invariants(tx)
    })
}

#[test]
fn case_33_backup_reopens_with_the_original_registry() -> Res<()> {
    let live = folder("33-live")?;
    let base_backup = folder("33-base-backup")?;
    let v1_backup = folder("33-v1-backup")?;
    let base_restore = folder("33-base-restored")?;
    let v1_restore = folder("33-v1-restored")?;
    let base = open_in(standard::MODULES, &live)?;
    base.run(&Ctx::system(), standard::load_demo)?;
    let actor = person(&base, "restore-seller", ALL)?;
    let manager = person(&base, "restore-manager", MANAGER)?;
    let (partner, _, _) = base.run(&Ctx::system(), old_order)?;
    let id = disk_quote(&base, actor, partner)?;
    let base_state = snapshot(&base)?;
    drop(base);
    copy_folder(&live, &base_backup)?;
    let extended = open_in(&modules(), &live)?;
    let approved = disk_quote(&extended, actor, partner)?;
    let saved = seed_approval(&extended, approved, manager)?;
    extended.run(&Ctx::system(), |tx| {
        tx.set(PARTNER, partner, REQUIRED, true)
    })?;
    let v1_state = snapshot(&extended)?;
    drop(extended);
    copy_folder(&live, &v1_backup)?;
    let next = open_in(&v2(), &live)?;
    next.run(&Ctx::user(actor), |tx| {
        tx.set(ORDER, id, APPROVAL_MEMO, "복구 시점 뒤의 값")
    })?;
    drop(next);
    copy_folder(&base_backup, &base_restore)?;
    let restored_base = open_in(standard::MODULES, &base_restore)?;
    assert!(
        snapshot(&restored_base)? == base_state,
        "설치 전 백업과 복구 자료가 다릅니다"
    );
    restored_base.run(&Ctx::user(actor), |tx| order::confirm(tx, id))?;
    restored_base.run(&Ctx::system(), |tx| confirmed(tx, id, &[10]))?;
    copy_folder(&v1_backup, &v1_restore)?;
    let restored_v1 = open_in(&modules(), &v1_restore)?;
    assert!(
        snapshot(&restored_v1)? == v1_state,
        "v1 백업과 복구 자료가 다릅니다"
    );
    restored_v1.run(&Ctx::system(), |tx| {
        assert_eq!(read_approval(tx, approved)?, saved);
        check::invariants(tx)
    })?;
    restored_v1.run(&Ctx::user(actor), |tx| order::confirm(tx, approved))?;
    restored_v1.run(&Ctx::system(), |tx| confirmed(tx, approved, &[10]))?;
    reject_confirm(&restored_v1, id, actor)
}

fn other_company(f: &Fixture) -> Res<(i64, i64)> {
    let actor = person(&f.app, "other-company-manager", MANAGER)?;
    f.app.run(&Ctx::system(), |tx| {
        let won = currency::of_company(tx)?;
        let other = tx.create(
            "res.company",
            vals! { "name" => "을", "currency_id" => won },
        )?;
        tx.write(
            "res.users",
            &[actor],
            vals! { "company_ids" => vec![other], "company_id" => other },
        )?;
        Ok((other, actor))
    })
}

#[test]
fn case_34_other_company_cannot_see_approve_or_confirm_order() -> Res<()> {
    let f = fixture()?;
    let (company, other) = other_company(&f)?;
    let id = f.app.run(&Ctx::user(other), |tx| {
        let vals = vals! { "name" => "을의 거래처", "company_id" => company, REQUIRED => true };
        let partner = tx.create(PARTNER, vals)?;
        quotation(tx, partner, f.product, other, false)
    })?;
    f.app.run(&Ctx::user(f.manager), |tx| {
        assert!(tx.search(ORDER, field("id").eq(id))?.is_empty());
        Ok(())
    })?;
    let mut page = Browser::of(&f.app, f.manager)?;
    page.visit(&format!("form/sale.order/{id}"))?;
    assert!(page.component("main", "run_review_approval").is_none());
    assert!(page.component("main", "run_confirm").is_none());
    let before = snapshot(&f.app)?;
    let denied = f
        .app
        .run(&Ctx::user(f.manager), |tx| press(tx, id, APPROVE));
    refused(&f.app, &before, denied, true, "판매 주문")?;
    let denied = f
        .app
        .run(&Ctx::user(f.manager), |tx| order::confirm(tx, id));
    refused(&f.app, &before, denied, true, "판매 주문")?;
    approve(&f.app, id, other)?;
    f.app.run(&Ctx::user(other), |tx| order::confirm(tx, id))?;
    f.app.run(&Ctx::system(), |tx| {
        assert_eq!(tx.link(ORDER, id, "company_id")?, Some(company));
        assert_eq!(read_approval(tx, id)?.by, Some(other));
        confirmed(tx, id, &[10])
    })
}

#[test]
fn case_35_shared_customer_does_not_share_order_approval() -> Res<()> {
    let f = fixture()?;
    let (company, other) = other_company(&f)?;
    let shared = f.app.run(&Ctx::system(), |tx| {
        tx.create(PARTNER, vals! { "name" => "공유 거래처", REQUIRED => true })
    })?;
    let own = quote(&f, shared, false)?;
    let saved = seed_approval(&f.app, own, f.manager)?;
    let theirs = f.app.run(&Ctx::user(other), |tx| {
        quotation(tx, shared, f.product, other, false)
    })?;
    f.app.run(&Ctx::system(), |tx| {
        assert_eq!(tx.link(ORDER, theirs, "company_id")?, Some(company));
        assert_eq!(tx.link(ORDER, theirs, "currency_id")?, saved.currency);
        Ok(())
    })?;
    reject_confirm(&f.app, theirs, other)?;
    approve(&f.app, theirs, other)?;
    f.app
        .run(&Ctx::user(other), |tx| order::confirm(tx, theirs))?;
    f.app.run(&Ctx::system(), |tx| {
        assert_eq!(tx.text(ORDER, own, "state")?, "draft");
        assert_eq!(read_approval(tx, own)?, saved);
        assert_eq!(read_approval(tx, theirs)?.by, Some(other));
        confirmed(tx, theirs, &[10])
    })
}

#[test]
fn case_36_reparenting_a_contact_changes_the_orders_representative() -> Res<()> {
    let f = fixture()?;
    let contact = address(&f, f.a, "소속을 옮길 담당자")?;
    let id = quote(&f, contact, false)?;
    let approved = seed_approval(&f.app, id, f.manager)?;
    f.app.run(&Ctx::user(f.manager), |tx| {
        tx.set(PARTNER, contact, "parent_id", f.b)?;
        assert_eq!(tx.link(ORDER, id, "partner_id")?, Some(contact));
        assert_eq!(tx.link(ORDER, id, "commercial_id")?, Some(f.b));
        assert_eq!(tx.link(ORDER, id, "currency_id")?, approved.currency);
        assert_eq!(tx.dec(ORDER, id, "total")?, approved.total);
        check::invariants(tx)
    })?;
    reject_confirm(&f.app, id, f.seller)
}

#[test]
fn case_37_hidden_approval_action_is_refused_directly() -> Res<()> {
    let f = fixture()?;
    let confirmed_order = quote(&f, f.a, false)?;
    let saved = seed_approval(&f.app, confirmed_order, f.manager)?;
    confirm_preserving(&f, confirmed_order, &saved, &[10])?;
    let cancelled = quote(&f, f.a, false)?;
    f.app
        .run(&Ctx::user(f.seller), |tx| order::cancel(tx, cancelled))?;
    for id in [
        quote(&f, f.u, false)?,
        quote(&f, f.u, true)?,
        confirmed_order,
        cancelled,
    ] {
        let page = order_form(&f.app, f.manager, id)?;
        let before = snapshot(&f.app)?;
        let result = f
            .app
            .run(&Ctx::user(f.manager), |tx| press(tx, id, APPROVE));
        refused(&f.app, &before, result, false, "지금 상태에서 '승인'")?;
        assert!(page.component("main", "run_review_approval").is_none());
    }
    Ok(())
}

#[test]
fn case_38_restoring_total_restores_the_previous_approvals_effect() -> Res<()> {
    let f = fixture()?;
    let (id, saved) = approve_fixture(&f)?;
    edit_line(&f, id, vals! { "quantity" => 11 }, 110)?;
    reject_confirm(&f.app, id, f.seller)?;
    edit_line(&f, id, vals! { "quantity" => 10 }, 100)?;
    confirm_preserving(&f, id, &saved, &[10])
}

#[test]
fn case_39_only_the_reviewed_values_can_be_approved() -> Res<()> {
    for changed in ["total", "customer", "currency"] {
        let f = fixture()?;
        let id = quote(&f, f.a, false)?;
        let mut page = order_form(&f.app, f.manager, id)?;
        let before = snapshot(&f.app)?;
        page.press("main", "run_review_approval", "action", &[])?;
        assert!(page.has("dialog"));
        assert_eq!(
            page.data("dialog", "/answers/quote_review/0/cells/total")
                .as_str(),
            Some("₩100")
        );
        unchanged(&f.app, &before)?;

        match changed {
            "total" => edit_line(&f, id, vals! { "quantity" => 11 }, 110)?,
            "customer" => change_partner(&f, id, f.b, f.b)?,
            _ => {
                switch_currency(&f, id)?;
                edit_line(&f, id, vals! { "unit_price" => 10 }, 100)?;
            }
        }
        let before = snapshot(&f.app)?;
        page.press("dialog", "run_approve", "action", &[])?;
        let notice = page.data("dialog", "/notice");
        assert!(
            notice
                .as_str()
                .is_some_and(|text| text.contains("견적이 바뀌었습니다")),
            "{changed}: {notice:?}"
        );
        unchanged(&f.app, &before)?;
        // A caller without the reviewed values is refused even with the manager's rights.
        let result = f
            .app
            .run(&Ctx::user(f.manager), |tx| press(tx, id, APPROVE));
        refused(&f.app, &before, result, false, "먼저 승인할 견적을 확인")?;
    }

    let f = fixture()?;
    let id = quote(&f, f.a, false)?;
    let mut stale_form = order_form(&f.app, f.manager, id)?;
    edit_line(&f, id, vals! { "quantity" => 11 }, 110)?;
    let before = snapshot(&f.app)?;
    stale_form.press("main", "run_review_approval", "action", &[])?;
    assert_eq!(
        stale_form
            .data("dialog", "/answers/quote_review/0/cells/total")
            .as_str(),
        Some("₩110")
    );
    unchanged(&f.app, &before)
}

#[test]
fn review_total_matches_the_form_in_won_and_dollars() -> Res<()> {
    let f = fixture()?;
    let won = quote(&f, f.a, false)?;
    edit_line(&f, won, vals! { "unit_price" => 62040 }, 620400)?;

    let dollars = quote(&f, f.a, false)?;
    switch_currency(&f, dollars)?;
    f.app.run(&Ctx::user(f.seller), |tx| {
        let line = first(&tx.links(ORDER, dollars, "line_ids")?, "외화 품목")?;
        tx.set(LINE, line, "unit_price", Dec::parse("123.45")?)?;
        assert_eq!(tx.dec(ORDER, dollars, "total")?, Dec::parse("1234.50")?);
        check::invariants(tx)
    })?;

    for (id, expected) in [(won, "₩620,400"), (dollars, "$1,234.50")] {
        let mut page = order_form(&f.app, f.manager, id)?;
        let header_amount = page.data("main", "/amount");
        assert_eq!(header_amount.as_str(), Some(expected));
        page.press("main", "run_review_approval", "action", &[])?;
        assert_eq!(
            page.data("dialog", "/answers/quote_review/0/cells/total"),
            header_amount
        );
    }
    Ok(())
}

#[test]
fn approval_fields_are_grouped_only_when_there_is_a_record() -> Res<()> {
    let f = fixture()?;
    let pending = quote(&f, f.a, false)?;
    let ordinary = quote(&f, f.u, false)?;
    let fields = [
        APPROVED_BY,
        APPROVED_AT,
        APPROVED_PARTNER,
        APPROVED_CURRENCY,
        APPROVED_TOTAL,
    ];
    for id in [pending, ordinary] {
        let page = order_form(&f.app, f.manager, id)?;
        assert!(page.component("main", "section_approval_record").is_none());
        for field in fields {
            assert!(page.component("main", field).is_none(), "{field}");
        }
    }
    approve(&f.app, pending, f.manager)?;
    let page = order_form(&f.app, f.manager, pending)?;
    let section = page
        .component("main", "section_approval_record")
        .ok_or_else(|| Error::Bug("승인 기록 섹션이 없습니다".to_string()))?;
    assert_eq!(section.str("title")?, "승인 기록");
    for field in fields {
        assert!(page.component("main", field).is_some(), "{field}");
        assert!(
            section.to_string().contains(field),
            "{field}이 승인 기록에 없습니다"
        );
    }
    Ok(())
}

fn review_is_inline(app: &App, manager: i64, id: i64, sent: bool) -> Res<()> {
    let page = order_form(app, manager, id)?;
    let header = page
        .component("main", "header")
        .ok_or_else(|| Error::Bug("견적 머리글이 없습니다".to_string()))?;
    assert!(page.component("main", "run_confirm").is_some());
    if sent {
        assert_eq!(header.str("primary")?, "run_confirm");
        let inline = header
            .get("actions")
            .and_then(|value| value.as_arr())
            .unwrap_or(&[]);
        assert!(
            inline
                .iter()
                .take(2)
                .any(|action| action.as_str() == Some("run_review_approval"))
        );
    } else {
        assert_eq!(header.str("primary")?, "run_review_approval");
    }
    Ok(())
}

#[test]
fn manager_has_an_inline_approval_button_when_approval_is_due() -> Res<()> {
    let f = fixture()?;
    for sent in [false, true] {
        let id = quote(&f, f.a, sent)?;
        review_is_inline(&f.app, f.manager, id, sent)?;
        approve(&f.app, id, f.manager)?;
        let page = order_form(&f.app, f.manager, id)?;
        let header = page
            .component("main", "header")
            .ok_or_else(|| Error::Bug("견적 머리글이 없습니다".to_string()))?;
        assert_eq!(
            header.str("primary")?,
            if sent { "run_confirm" } else { "run_send" }
        );
        edit_line(&f, id, vals! { "quantity" => 11 }, 110)?;
        review_is_inline(&f.app, f.manager, id, sent)?;
    }
    let ordinary = quote(&f, f.u, false)?;
    let page = order_form(&f.app, f.manager, ordinary)?;
    assert!(page.component("main", "run_review_approval").is_none());
    Ok(())
}

#[test]
fn case_40_confirmed_quantity_and_price_increases_are_rejected() -> Res<()> {
    let f = fixture()?;
    let (id, saved) = approve_fixture(&f)?;
    confirm_preserving(&f, id, &saved, &[10])?;
    for changes in [vals! { "quantity" => 11 }, vals! { "unit_price" => 11 }] {
        let before = snapshot(&f.app)?;
        let result = edit_line(&f, id, changes, 110);
        refused(&f.app, &before, result, false, "승인 한도")?;
    }
    let before = snapshot(&f.app)?;
    let saved = f.app.run(&Ctx::user(f.seller), |tx| {
        let line = first(&tx.links(ORDER, id, "line_ids")?, "품목")?;
        let seen = tx.int(ORDER, id, "write_seq")?;
        tx.save(
            ORDER,
            Some(id),
            seen,
            vals! { "line_ids" => vec![Cmd::Update(line, vals! { "unit_price" => 11 })] },
        )
    });
    refused(&f.app, &before, saved, false, "승인 한도")?;
    edit_line(&f, id, vals! { "quantity" => 9 }, 90)?;
    edit_line(&f, id, vals! { "quantity" => 10 }, 100)
}

#[test]
fn case_41_manager_can_authorize_a_higher_limit_for_a_confirmed_order() -> Res<()> {
    let f = fixture()?;
    let (id, saved) = approve_fixture(&f)?;
    confirm_preserving(&f, id, &saved, &[10])?;
    let before = snapshot(&f.app)?;
    let result = f
        .app
        .run(&Ctx::user(f.seller), |tx| press(tx, id, "review_limit"));
    refused(&f.app, &before, result, true, "권한")?;

    let mut stale = order_form(&f.app, f.manager, id)?;
    stale.press("main", "run_review_limit", "action", &[])?;
    assert!(stale.has("dialog"));
    edit_line(&f, id, vals! { "quantity" => 9 }, 90)?;
    let before = snapshot(&f.app)?;
    stale.put("dialog", "/answers/new_limit", mbase::Json::from("110"));
    stale.press("dialog", "run_approve_limit", "action", &[])?;
    assert!(
        stale
            .data("dialog", "/notice")
            .to_string()
            .contains("바뀌었습니다")
    );
    unchanged(&f.app, &before)?;
    edit_line(&f, id, vals! { "quantity" => 10 }, 100)?;

    let mut current = order_form(&f.app, f.manager, id)?;
    current.press("main", "run_review_limit", "action", &[])?;
    current.put("dialog", "/answers/new_limit", mbase::Json::from("110"));
    current.press("dialog", "run_approve_limit", "action", &[])?;
    assert!(
        !current.has("dialog"),
        "{:?}",
        current.data("dialog", "/notice")
    );
    f.app.run(&Ctx::user(f.manager), |tx| {
        assert_eq!(read_approval(tx, id)?.total, Dec::from(110));
        assert_eq!(tx.dec(ORDER, id, "total")?, Dec::from(100));
        Ok(())
    })?;
    edit_line(&f, id, vals! { "unit_price" => 11 }, 110)?;
    let before = snapshot(&f.app)?;
    let result = edit_line(&f, id, vals! { "unit_price" => 12 }, 120);
    refused(&f.app, &before, result, false, "승인 한도")
}

#[test]
fn case_42_confirmed_order_without_an_approval_can_still_be_edited() -> Res<()> {
    let f = fixture()?;
    let id = quote(&f, f.u, false)?;
    f.app
        .run(&Ctx::user(f.seller), |tx| order::confirm(tx, id))?;
    f.app.run(&Ctx::system(), |tx| {
        tx.write(PARTNER, &[f.u], vals! { REQUIRED => true })
    })?;
    edit_line(&f, id, vals! { "quantity" => 11 }, 110)
}
