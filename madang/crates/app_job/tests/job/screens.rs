//! The screens, as each of the people gets them.

use crate::setup::*;
use app_account::entry;
use app_job::{MANAGER, OWNER, USER};
use mbase::Res;
use mkernel::*;
use mui::App;
use mui::testing::{Browser, open, user};

const FOLDER: &str = env!("CARGO_TARGET_TMPDIR");
const AMOUNT: &str = "7654321";

/// A project of `chief` with 7,654,321 spent and as much promised.
fn office() -> Res<(App, i64, i64, i64)> {
    let app = open(&MODULES)?;
    let chief = user(&app, "chief", &[OWNER])?;
    let member = user(&app, "member", &[USER, app_purchase::USER])?;
    let job = app.run(&Ctx::system(), |tx| {
        let vals = vals! {
            "name" => "설비 납품", "user_id" => chief, "member_ids" => vec![member],
        };
        let job = tx.create(JOB, vals)?;
        let own = part(tx, job, "제작")?;
        let shop = vendor(tx, "가온지업")?;
        let (work, steel) = (service(tx, "제작")?, product(tx, "강판", "0")?);
        let order = buy(
            tx,
            shop,
            own,
            &[(work, "2", "7654321"), (steel, "5", "100")],
        )?;
        receive(tx, order, &["5"])?;
        let bill = draft(tx, order, "1", TODAY)?;
        entry::post(tx, &[bill])?;
        Ok(job)
    })?;
    Ok((app, chief, member, job))
}

/// What stands on the page, with every number as it is without commas.
fn page(browser: &Browser) -> String {
    format!("{:?}", browser.data("main", "")).replace(',', "")
}

#[test]
fn the_chief_sees_what_it_costs() -> Res<()> {
    let (app, chief, _, job) = office()?;
    let mut chief = Browser::of(&app, chief)?;
    for route in ["list/job.job", "list/job.element", "list/job.cost"] {
        chief.visit(route)?;
        assert_eq!(
            chief.data("main", "/notice").as_str().unwrap_or(""),
            "",
            "{route}"
        );
        chief.save(FOLDER, &route.replace('/', "_"))?;
    }
    assert!(page(&chief).contains(AMOUNT), "{}", page(&chief));
    chief.visit(&format!("form/job.job/{job}"))?;
    chief.save(FOLDER, "form_job")?;
    assert!(page(&chief).contains(AMOUNT), "{}", page(&chief));
    let row = app.run(&Ctx::system(), |tx| {
        tx.find(COST, field("is_total").eq(true))
    })?;
    chief.visit(&format!("form/job.cost/{}", row.unwrap()))?;
    chief.save(FOLDER, "form_cost")?;
    assert!(page(&chief).contains(AMOUNT));
    chief.visit("home")?;
    Ok(())
}

/// The member may buy, but the numbers of the project are nowhere for them: not on its page, not in a list, not in the
/// search. The orders are, for these are their work.
#[test]
fn a_member_sees_no_amount() -> Res<()> {
    let (app, _, member, job) = office()?;
    let mut member = Browser::of(&app, member)?;
    for route in [
        format!("form/job.job/{job}"),
        "list/job.job".to_string(),
        "list/job.element".to_string(),
        "home".to_string(),
    ] {
        member.visit(&route)?;
        assert!(!page(&member).contains(AMOUNT), "{route}");
    }
    let row = app.run(&Ctx::system(), |tx| {
        tx.find(COST, field("is_total").eq(true))
    })?;
    for route in [
        "list/job.cost".to_string(),
        format!("form/job.cost/{}", row.unwrap()),
    ] {
        let _ = member.visit(&route);
        assert!(!page(&member).contains(AMOUNT), "{route}");
    }
    Ok(())
}

#[test]
fn the_setup_is_for_the_manager() -> Res<()> {
    let (app, ..) = office()?;
    let boss = user(&app, "boss", &[MANAGER])?;
    let mut boss = Browser::of(&app, boss)?;
    boss.visit("list/job.kind")?;
    assert!(page(&boss).contains("외주비"));
    boss.visit("list/job.cost")?;
    assert!(page(&boss).contains(AMOUNT));
    Ok(())
}

/// From the project to the invoice on the screen, and nothing of it for a member.
#[test]
fn the_chief_claims_on_the_screen() -> Res<()> {
    let app = open(&MODULES)?;
    let chief = user(&app, "chief", &[OWNER])?;
    let member = user(&app, "member", &[USER])?;
    let (job, made) = app.run(&Ctx::system(), |tx| {
        let vals = vals! {
            "name" => "설비 납품", "user_id" => chief, "member_ids" => vec![member], "held_percent" => 5,
        };
        let job = tx.create(JOB, vals)?;
        let own = part(tx, job, "제작")?;
        let customer = vendor(tx, "모의고객")?;
        let work = service(tx, "설치")?;
        let row = vals! {
            "product_id" => work, "quantity" => 1, "unit_price" => 7_654_321,
            "invoice_rule" => "amount", app_job::OF => own,
        };
        let vals = vals! {
            "partner_id" => customer, "user_id" => None::<i64>, "line_ids" => vec![Cmd::Create(row)],
        };
        let order = tx.create("sale.order", vals)?;
        app_sale::order::confirm(tx, order)?;
        Ok((job, app_job::claim::open(tx, job, order)?))
    })?;
    let mut chief = Browser::of(&app, chief)?;
    for route in [
        "list/job.claim".to_string(),
        format!("form/job.claim/{made}"),
        format!("form/job.job/{job}"),
        "home".to_string(),
    ] {
        chief.visit(&route)?;
        chief.save(FOLDER, &format!("claim_{}", route.replace('/', "_")))?;
        assert!(page(&chief).contains("작성 중인 기성"), "{route}");
    }
    let mut member = Browser::of(&app, member)?;
    for route in [
        "list/job.claim".to_string(),
        format!("form/job.claim/{made}"),
        format!("form/job.job/{job}"),
        "home".to_string(),
    ] {
        let _ = member.visit(&route);
        assert!(!page(&member).contains(AMOUNT), "{route}");
        assert!(!page(&member).contains("작성 중인 기성"), "{route}");
    }
    Ok(())
}

/// Whoever sells has the contract in sight, but not among the orders to invoice: its invoices come from the claims.
#[test]
fn a_claimed_contract_is_no_order_to_invoice() -> Res<()> {
    let app = open(&MODULES)?;
    let seller = user(&app, "seller", &[app_crm::OWN])?;
    let (claimed, free) = app.run(&Ctx::system(), |tx| {
        let job = job(tx, "포장 설비")?;
        let element = part(tx, job, "제작")?;
        let customer = vendor(tx, "모의고객")?;
        let work = service(tx, "설치")?;
        let mut made = Vec::new();
        for element in [Some(element), None] {
            let row = vals! {
                "product_id" => work, "quantity" => 1, "unit_price" => 1_000_000,
                "invoice_rule" => "amount", app_job::OF => element,
            };
            let vals = vals! {
                "partner_id" => customer, "user_id" => seller, "line_ids" => vec![Cmd::Create(row)],
            };
            let order = tx.create("sale.order", vals)?;
            app_sale::order::confirm(tx, order)?;
            made.push(order);
        }
        Ok((made[0], made[1]))
    })?;
    let mut seller = Browser::of(&app, seller)?;
    seller.visit("home")?;
    let work = seller.data("main", "/queues/sale.due/items");
    let waiting: Vec<&str> = work
        .as_arr()
        .unwrap_or(&[])
        .iter()
        .filter_map(|it| it.get("id")?.as_str())
        .collect();
    assert_eq!(waiting, [free.to_string().as_str()]);
    for (order, has_button) in [(claimed, false), (free, true)] {
        seller.visit(&format!("form/sale.order/{order}"))?;
        for button in ["run_invoice", "run_invoice_some"] {
            let found = format!("{:?}", seller.component("main", "header"));
            assert_eq!(
                found.contains(&format!("\"{button}\"")),
                has_button,
                "{order} {button}: {found}"
            );
        }
        let told = seller.component("main", "warning");
        let told = told.is_some_and(|told| told.to_string().contains("'기성 청구'에서"));
        assert_eq!(told, !has_button);
    }
    Ok(())
}
