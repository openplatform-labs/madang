mod safety;
mod varied;

use app_account::{category, entry, settings};
use app_stock::{check, complete, moves, plan, returns, transfer, value, warehouse};
use mbase::crypto::{sha256, to_hex};
use mbase::{Dec, Error, Res};
use mkernel::*;
use mpackage::{
    declare::{self, Base},
    store,
};
use mprogram::standard;
use mui::testing::{Browser, open_in, open_with, user};
use mui::{App, Module, no_screens};
use std::fs;
use std::path::{Path, PathBuf};

const PACKAGE: &str = include_str!("../../../packages/manufacturing.mod");
const BOM: &str = "manufacturing.bom";
const MATERIAL: &str = "manufacturing.material";
const WORK: &str = "manufacturing.work";
const USER: &str = "manufacturing.user";
const MANAGER: &str = "manufacturing.manager";
const WORK_LINK: &str = "manufacturing_work_id";
const COUNTER: &str = "clearing_account_id";
const CLEARING_SEED: &str = "manufacturing.clearing";
const KIND: &str = "manufacturing";
const REVIEW: &str = "finish";
const FINISH: &str = "finish_confirm";
const CANCEL: &str = "cancel";

const PRODUCT: &str = "product.product";
const ACCOUNT: &str = "account.account";
const LINE: &str = "account.move.line";
const RAW: &str = "고무 원료";
const FINISHED: &str = "고무 패드";
const REFUSE_POST: &str = "시험에서 완제품 전기를 거절했습니다.";

struct Fixture {
    app: App,
    clerk: i64,
    manager: i64,
    buyer: i64,
    raw: i64,
    product: i64,
    work: i64,
    bom: i64,
}

fn open_file(extra: &[Module]) -> Res<App> {
    open_texts(&[PACKAGE.to_string()], extra)
}

fn open_texts(texts: &[String], extra: &[Module]) -> Res<App> {
    let names = standard::names_of(standard::MODULES)?;
    let mut modules = standard::MODULES.to_vec();
    modules.extend_from_slice(extra);
    let base = Base {
        modules: &modules,
        names: &names,
    };
    let (registry, channels) = declare::load(&base, texts).map_err(|faults| {
        let lines: Vec<String> = faults.iter().map(|fault| fault.to_string()).collect();
        Error::Bug(lines.join("\n"))
    })?;
    open_with(registry, channels, None)
}

fn need<T>(value: Option<T>, what: &str) -> Res<T> {
    value.ok_or_else(|| Error::Bug(format!("시험 자료가 없습니다: {what}")))
}

fn one(ids: &[i64]) -> Res<i64> {
    match ids {
        [id] => Ok(*id),
        _ => Err(Error::Bug(format!(
            "시험 자료가 한 건이어야 합니다: {ids:?}"
        ))),
    }
}

fn reference(tx: &mut Tx, model: &str, id: i64, key: &str) -> Res<i64> {
    need(tx.link(model, id, key)?, key)
}

fn product(tx: &mut Tx, name: &str, code: &str) -> Res<i64> {
    let account = tx.create(
        ACCOUNT,
        vals! { "name" => name, "code" => code, "type" => "inventory" },
    )?;
    let unit = tx.xid(if name == RAW {
        "base.unit/kg"
    } else {
        "base.unit/piece"
    })?;
    let goods = tx.create(
        PRODUCT,
        vals! { "name" => name, "is_stocked" => true, "unit_id" => unit },
    )?;
    let parent = reference(tx, PRODUCT, goods, "category_id")?;
    let category = tx.create(
        "product.category",
        vals! { "name" => name, "parent_id" => parent, "stock_id" => account },
    )?;
    tx.write(PRODUCT, &[goods], vals! { "category_id" => category })?;
    Ok(goods)
}

fn movement(tx: &mut Tx, goods: i64, quantity: i64, kind: transfer::Kind, set: Vals) -> Res<()> {
    let company = tx.xid("base.company")?;
    let plan = plan::Plan {
        kind,
        warehouse: warehouse::of_company(tx, company)?,
        partner: None,
        date: tx.today(),
        origin: "관문 2 시험 자료".to_string(),
        set: Vals::new(),
        wants: vec![plan::Want {
            product: goods,
            quantity: Dec::from_int(quantity)?,
            unit: reference(tx, PRODUCT, goods, "unit_id")?,
            set,
        }],
    };
    let id = need(plan::create(tx, &plan)?, "입출고")?;
    complete::complete(tx, id, plan.date)?;
    check::invariants(tx)
}

fn receive(tx: &mut Tx, goods: i64, quantity: i64, price: i64) -> Res<()> {
    movement(
        tx,
        goods,
        quantity,
        transfer::Kind::In,
        vals! { "unit_cost" => price },
    )
}

fn setup(app: App, receipts: &[(i64, i64)], used: i64) -> Res<Fixture> {
    let clerk = user(&app, "manufacturing-clerk", &[USER])?;
    let manager = user(&app, "manufacturing-manager", &[MANAGER])?;
    let buyer = user(&app, "warehouse-only", &[app_stock::USER])?;
    let (raw, product) = app.run(&Ctx::system(), |tx| {
        let raw = product(tx, RAW, "MFG-RAW")?;
        let product = product(tx, FINISHED, "MFG-FG")?;
        for (quantity, price) in receipts {
            receive(tx, raw, *quantity, *price)?;
        }
        Ok((raw, product))
    })?;
    let bom = app.run(&Ctx::user(manager), |tx| {
        tx.create(
            BOM,
            vals! { "name" => "고무 패드 배합표", "product_id" => product, "product_qty" => 3,
                "material_ids" => vec![Cmd::Create(vals! { "product_id" => raw, "quantity" => used })] },
        )
    })?;
    let work = app.run(&Ctx::user(clerk), |tx| {
        tx.create(WORK, vals! { "name" => "배합 작업", "bom_id" => bom })
    })?;
    Ok(Fixture {
        app,
        clerk,
        manager,
        buyer,
        raw,
        product,
        work,
        bom,
    })
}

fn fixture() -> Res<Fixture> {
    setup(open_file(&[])?, &[(12, 1250)], 6)
}

fn review(f: &Fixture) -> Res<Vals> {
    f.app.run(&Ctx::user(f.clerk), |tx| {
        match tx.run_action(WORK, REVIEW, &[f.work], &Vals::new())? {
            Outcome::Dialog { args, .. } => Ok(args),
            other => Err(Error::Bug(format!(
                "완료 검토 대화상자가 필요합니다: {other:?}"
            ))),
        }
    })
}

fn finish(f: &Fixture, args: &Vals) -> Res<Outcome> {
    f.app.run(&Ctx::user(f.clerk), |tx| {
        tx.run_action(WORK, FINISH, &[f.work], args)
    })
}

fn run(f: &Fixture) -> Res<()> {
    finish(f, &review(f)?)?;
    f.app.run(&Ctx::system(), check::invariants)
}

fn stock(tx: &mut Tx, product: i64, quantity: i64, amount: i64) -> Res<()> {
    let company = tx.xid("base.company")?;
    let worth = value::stock_of(tx, product, company)?;
    let rows = tx.search(
        value::MODEL,
        field("product_id")
            .eq(product)
            .and(field("company_id").eq(company)),
    )?;
    let total = tx.sum(value::MODEL, &rows, "total")?;
    let account = category::account_for(tx, product, category::Purpose::Stock)?;
    let booked = app_valuation::balances(tx, product, company)?;
    assert_eq!(worth.quantity, Dec::from_int(quantity)?);
    assert_eq!(worth.value, Dec::from_int(amount)?);
    assert_eq!(total, worth.value);
    assert_eq!(booked.get(&account).copied().unwrap_or(Dec::ZERO), total);
    assert!(
        booked
            .iter()
            .all(|(id, balance)| *id == account || balance.is_zero())
    );
    let lines = tx.search(
        LINE,
        field("account_id")
            .eq(account)
            .and(field("state").eq("posted")),
    )?;
    assert_eq!(tx.sum(LINE, &lines, "balance")?, total);
    Ok(())
}

fn row(tx: &mut Tx, work: i64, product: i64) -> Res<i64> {
    one(&tx.search(
        value::MODEL,
        field("move_id.manufacturing_work_id")
            .eq(work)
            .and(field("product_id").eq(product)),
    )?)
}

fn made(tx: &mut Tx, f: &Fixture, materials: i64, quantity: i64, amount: i64) -> Res<()> {
    assert_eq!(tx.text(WORK, f.work, "state")?, "done");
    assert_eq!(tx.date(WORK, f.work, "done_date")?, Some(tx.today()));
    let transfers = tx.links(WORK, f.work, "transfer_ids")?;
    assert_eq!(transfers.len(), 2);
    for (product, qty, total) in [(f.raw, materials, amount), (f.product, quantity, amount)] {
        let item = row(tx, f.work, product)?;
        let expected_qty = if product == f.raw {
            Dec::from_int(qty)?.neg()?
        } else {
            Dec::from_int(qty)?
        };
        let expected_total = if product == f.raw {
            Dec::from_int(total)?.neg()?
        } else {
            Dec::from_int(total)?
        };
        assert_eq!(tx.text(value::MODEL, item, "kind")?, KIND);
        assert_eq!(tx.dec(value::MODEL, item, "quantity")?, expected_qty);
        assert_eq!(tx.dec(value::MODEL, item, "amount")?, expected_total);
        assert_eq!(tx.dec(value::MODEL, item, "total")?, expected_total);
        assert_eq!(tx.dec(value::MODEL, item, "correction")?, Dec::ZERO);
        let transfer = reference(tx, value::MODEL, item, "transfer_id")?;
        assert!(transfers.contains(&transfer));
        assert_eq!(tx.text(transfer::MODEL, transfer, "state")?, "done");
        assert_eq!(tx.link(transfer::MODEL, transfer, WORK_LINK)?, Some(f.work));
        assert_eq!(
            tx.date(transfer::MODEL, transfer, "done_date")?,
            Some(tx.today())
        );
        assert_eq!(tx.date(value::MODEL, item, "date")?, Some(tx.today()));
    }
    check::invariants(tx)
}

fn clearing(tx: &mut Tx, expected: i64) -> Res<()> {
    let account = tx.xid(CLEARING_SEED)?;
    let lines = tx.search(
        LINE,
        field("account_id")
            .eq(account)
            .and(field("state").eq("posted")),
    )?;
    assert_eq!(tx.sum(LINE, &lines, "balance")?, Dec::ZERO);
    let expected = Dec::from_int(expected)?;
    assert_eq!(tx.sum(LINE, &lines, "debit")?, expected);
    assert_eq!(tx.sum(LINE, &lines, "credit")?, expected);
    Ok(())
}

fn dump(app: &App) -> Res<String> {
    app.run(&Ctx::system(), |tx| tx.dump())
}

fn reject<T: std::fmt::Debug>(
    app: &App,
    before: &str,
    result: Res<T>,
    access: bool,
    text: &str,
) -> Res<()> {
    let message = match result {
        Err(Error::Invalid(message)) if !access => message,
        Err(Error::Access(message)) if access => message,
        other => {
            return Err(Error::Bug(format!(
                "예상한 '{text}' 거절이 아닙니다: {other:?}"
            )));
        }
    };
    assert!(message.contains(text), "{message}");
    assert_eq!(dump(app)?, before);
    app.run(&Ctx::system(), check::invariants)
}

#[test]
fn case_01_07_quantity_value_and_double_entry() -> Res<()> {
    let f = fixture()?;
    run(&f)?;
    f.app.run(&Ctx::system(), |tx| {
        made(tx, &f, 6, 3, 7500)?;
        stock(tx, f.raw, 6, 7500)?;
        stock(tx, f.product, 3, 7500)?;
        let counter = tx.xid(CLEARING_SEED)?;
        let mut entries = Vec::new();
        for (goods, consumed) in [(f.raw, true), (f.product, false)] {
            let row = row(tx, f.work, goods)?;
            let journal = reference(tx, value::MODEL, row, "entry_id")?;
            let inventory = category::account_for(tx, goods, category::Purpose::Stock)?;
            let (debit, credit) = if consumed {
                (counter, inventory)
            } else {
                (inventory, counter)
            };
            assert_eq!(tx.text(entry::MODEL, journal, "state")?, "posted");
            let items = tx.links(entry::MODEL, journal, "line_ids")?;
            assert_eq!(items.len(), 2);
            for item in items {
                let account = reference(tx, LINE, item, "account_id")?;
                let amounts = (tx.dec(LINE, item, "debit")?, tx.dec(LINE, item, "credit")?);
                let total = Dec::from(7500);
                if account == debit {
                    assert_eq!(amounts, (total, Dec::ZERO));
                } else {
                    assert_eq!(account, credit);
                    assert_eq!(amounts, (Dec::ZERO, total));
                }
            }
            entries.push(journal);
        }
        let [first, second] = entries.as_slice() else {
            return Err(Error::Bug("전표가 두 건이어야 합니다.".to_string()));
        };
        assert_ne!(first, second);
        clearing(tx, 7500)
    })
}

#[test]
fn case_02_08_rounding_and_last_issue() -> Res<()> {
    let f = setup(open_file(&[])?, &[(12, 1250)], 5)?;
    run(&f)?;
    f.app.run(&Ctx::system(), |tx| {
        made(tx, &f, 5, 3, 6250)?;
        stock(tx, f.raw, 7, 8750)?;
        stock(tx, f.product, 3, 6250)?;
        clearing(tx, 6250)?;
        let before = tx.search(value::MODEL, field("product_id").eq(f.product))?;
        for _ in 0..3 {
            movement(tx, f.product, 1, transfer::Kind::Out, Vals::new())?;
        }
        stock(tx, f.product, 0, 0)?;
        let issued = tx.search(
            value::MODEL,
            field("product_id")
                .eq(f.product)
                .and(field("id").not_in(before)),
        )?;
        assert_eq!(issued.len(), 3);
        let cogs = category::account_for(tx, f.product, category::Purpose::CostOfSales)?;
        let mut total = Dec::ZERO;
        for row in issued {
            total = total.add(tx.dec(value::MODEL, row, "total")?)?;
            let entry = reference(tx, value::MODEL, row, "entry_id")?;
            let debit = one(&tx.search(
                LINE,
                field("move_id").eq(entry).and(field("account_id").eq(cogs)),
            )?)?;
            assert_eq!(
                tx.dec(LINE, debit, "debit")?,
                tx.dec(value::MODEL, row, "total")?.neg()?
            );
        }
        assert_eq!(total, Dec::from(-6250));
        clearing(tx, 6250)
    })
}

#[test]
fn case_03_moving_average() -> Res<()> {
    let f = setup(open_file(&[])?, &[(4, 1000), (8, 1600)], 6)?;
    run(&f)?;
    f.app.run(&Ctx::system(), |tx| {
        made(tx, &f, 6, 3, 8400)?;
        stock(tx, f.raw, 6, 8400)?;
        stock(tx, f.product, 3, 8400)?;
        clearing(tx, 8400)
    })
}

#[test]
fn case_04_existing_finished_stock() -> Res<()> {
    let f = fixture()?;
    let opening = f.app.run(&Ctx::system(), |tx| {
        receive(tx, f.product, 2, 1500)?;
        one(&tx.search(value::MODEL, field("product_id").eq(f.product))?)
    })?;
    run(&f)?;
    f.app.run(&Ctx::system(), |tx| {
        made(tx, &f, 6, 3, 7500)?;
        stock(tx, f.product, 5, 10500)?;
        let company = tx.xid("base.company")?;
        assert_eq!(
            value::stock_of(tx, f.product, company)?.cost,
            Dec::from(2100)
        );
        assert_eq!(tx.dec(value::MODEL, opening, "total")?, Dec::from(3000));
        let old_entry = reference(tx, value::MODEL, opening, "entry_id")?;
        let inventory = category::account_for(tx, f.product, category::Purpose::Stock)?;
        let debit = one(&tx.search(
            LINE,
            field("move_id")
                .eq(old_entry)
                .and(field("account_id").eq(inventory)),
        )?)?;
        assert_eq!(tx.dec(LINE, debit, "debit")?, Dec::from(3000));
        clearing(tx, 7500)
    })
}

fn revalue(tx: &mut Tx, goods: i64, new_cost: i64, difference: i64) -> Res<()> {
    value::revalue(tx, goods, Dec::from_int(new_cost)?, tx.today(), "원가 조정")?;
    let adjustment = one(&tx.search(
        value::MODEL,
        field("product_id")
            .eq(goods)
            .and(field("kind").eq("revalue")),
    )?)?;
    assert_eq!(
        tx.dec(value::MODEL, adjustment, "total")?,
        Dec::from_int(difference)?
    );
    check::invariants(tx)
}

#[test]
fn case_05_later_raw_revaluation() -> Res<()> {
    let f = fixture()?;
    run(&f)?;
    f.app.run(&Ctx::system(), |tx| {
        revalue(tx, f.raw, 1400, 900)?;
        made(tx, &f, 6, 3, 7500)?;
        stock(tx, f.raw, 6, 8400)?;
        stock(tx, f.product, 3, 7500)?;
        clearing(tx, 7500)
    })
}

#[test]
fn case_06_later_cost_after_finished_stock_has_been_issued() -> Res<()> {
    let f = fixture()?;
    run(&f)?;
    f.app.run(&Ctx::system(), |tx| {
        movement(tx, f.product, 1, transfer::Kind::Out, Vals::new())?;
        revalue(tx, f.product, 2800, 600)?;
        made(tx, &f, 6, 3, 7500)?;
        stock(tx, f.product, 2, 5600)?;
        let issued = one(&tx.search(
            value::MODEL,
            field("product_id")
                .eq(f.product)
                .and(field("kind").eq("customer")),
        )?)?;
        assert_eq!(tx.dec(value::MODEL, issued, "total")?, Dec::from(-2500));
        let journal = reference(tx, value::MODEL, issued, "entry_id")?;
        let cogs = category::account_for(tx, f.product, category::Purpose::CostOfSales)?;
        let debit = one(&tx.search(
            LINE,
            field("move_id")
                .eq(journal)
                .and(field("account_id").eq(cogs)),
        )?)?;
        assert_eq!(tx.dec(LINE, debit, "debit")?, Dec::from(2500));
        clearing(tx, 7500)
    })
}

#[test]
fn case_09_10_repeat_and_two_review_sessions() -> Res<()> {
    let f = fixture()?;
    let first = review(&f)?;
    let mut second = Browser::of(&f.app, f.clerk)?;
    second.visit(&format!("form/{}/{}", WORK, f.work))?;
    second.press("main", "run_finish", "action", &[])?;
    assert!(second.has("dialog"));
    finish(&f, &first)?;
    let before = dump(&f.app)?;
    for attempted in [&first, &Vals::new()] {
        reject(&f.app, &before, finish(&f, attempted), false, "지금 상태")?;
    }
    second.press("dialog", "run_finish_confirm", "action", &[])?;
    assert!(
        second
            .data("dialog", "/notice")
            .to_string()
            .contains("지금 상태")
    );
    assert_eq!(dump(&f.app)?, before);
    f.app.run(&Ctx::system(), |tx| made(tx, &f, 6, 3, 7500))
}

#[test]
fn case_11_insufficient_raw_material() -> Res<()> {
    let f = setup(open_file(&[])?, &[(5, 1250)], 6)?;
    let args = review(&f)?;
    let before = dump(&f.app)?;
    let failure = finish(&f, &args);
    assert!(
        matches!(&failure, Err(Error::Invalid(message)) if message.contains(RAW) && message.contains("1 kg 모자랍니다"))
    );
    reject(&f.app, &before, failure, false, RAW)?;
    f.app.run(&Ctx::system(), |tx| {
        stock(tx, f.raw, 5, 6250)?;
        stock(tx, f.product, 0, 0)
    })
}

const REJECTOR: &str = "manufacturing_test_block";
const REJECT_MODULE: Module = Module {
    models: setup_refusal,
    screens: no_screens,
    admin: no_screens,
};

fn setup_refusal(b: &mut Builder) -> Res<()> {
    b.extend("res.company")
        .field(REJECTOR, boolean("전기 거절"))
        .done()?;
    b.extend(entry::MODEL)
        .before("post", refuse_finished)
        .done()
}

fn refuse_finished(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let lines = tx.links(entry::MODEL, *id, "line_ids")?;
        for line in lines {
            let Some(goods) = tx.link(LINE, line, "stock_product_id")? else {
                continue;
            };
            if tx.text(PRODUCT, goods, "name")? != FINISHED {
                continue;
            }
            let work = tx.search(
                WORK,
                field("bom_id.product_id")
                    .eq(goods)
                    .and(field("company_id.manufacturing_test_block").eq(true)),
            )?;
            if work.is_empty() {
                continue;
            }
            let work = one(&work)?;
            let bom = reference(tx, WORK, work, "bom_id")?;
            let material = one(&tx.links(BOM, bom, "material_ids")?)?;
            let raw = reference(tx, MATERIAL, material, "product_id")?;
            let consumed = row(tx, work, raw)?;
            let posted = reference(tx, value::MODEL, consumed, "entry_id")?;
            assert_eq!(tx.text(entry::MODEL, posted, "state")?, "posted");
            return Err(Error::Invalid(REFUSE_POST.to_string()));
        }
    }
    Ok(())
}

#[test]
fn case_12_14_late_posting_refusal_and_retry() -> Res<()> {
    let f = setup(open_file(&[REJECT_MODULE])?, &[(12, 1250)], 6)?;
    f.app.run(&Ctx::system(), |tx| {
        let company = tx.xid("base.company")?;
        tx.set("res.company", company, REJECTOR, true)
    })?;
    let args = review(&f)?;
    let before = dump(&f.app)?;
    reject(&f.app, &before, finish(&f, &args), false, REFUSE_POST)?;
    f.app.run(&Ctx::system(), |tx| {
        stock(tx, f.raw, 12, 15000)?;
        stock(tx, f.product, 0, 0)?;
        clearing(tx, 0)?;
        let company = tx.xid("base.company")?;
        tx.set("res.company", company, REJECTOR, false)
    })?;
    run(&f)?;
    f.app.run(&Ctx::system(), |tx| made(tx, &f, 6, 3, 7500))
}

#[test]
fn case_13_soft_and_hard_locks_use_the_same_first_open_day() -> Res<()> {
    for lock in ["lock_date", "hard_lock_date"] {
        let f = fixture()?;
        let open_day = f.app.run(&Ctx::system(), |tx| {
            let company = tx.xid("base.company")?;
            let config = one(&tx.search(settings::MODEL, field("company_id").eq(company))?)?;
            let today = tx.today();
            tx.set(settings::MODEL, config, lock, today)?;
            today.add_days(1)
        })?;
        run(&f)?;
        f.app.run(&Ctx::system(), |tx| {
            made(tx, &f, 6, 3, 7500)?;
            for goods in [f.raw, f.product] {
                let row = row(tx, f.work, goods)?;
                let journal = reference(tx, value::MODEL, row, "entry_id")?;
                assert_eq!(tx.date(entry::MODEL, journal, "date")?, Some(open_day));
            }
            clearing(tx, 7500)
        })?;
    }
    Ok(())
}

#[test]
fn case_15_immutable_done_and_cancellable_draft() -> Res<()> {
    let cancelled = fixture()?;
    cancelled.app.run(&Ctx::user(cancelled.clerk), |tx| {
        tx.run_action(WORK, CANCEL, &[cancelled.work], &Vals::new())?;
        assert_eq!(tx.text(WORK, cancelled.work, "state")?, "cancelled");
        Ok(())
    })?;
    let before = dump(&cancelled.app)?;
    reject(
        &cancelled.app,
        &before,
        review(&cancelled),
        false,
        "지금 상태",
    )?;
    let f = fixture()?;
    run(&f)?;
    let before = dump(&f.app)?;
    let cancel = f.app.run(&Ctx::user(f.clerk), |tx| {
        tx.run_action(WORK, CANCEL, &[f.work], &Vals::new())
    });
    reject(&f.app, &before, cancel, false, "지금 상태")?;
    for change in [vals! { "name" => "수정" }, vals! { "state" => "draft" }] {
        let update = f.app.run(&Ctx::user(f.manager), |tx| {
            tx.write(WORK, &[f.work], change)
        });
        reject(&f.app, &before, update, true, "권한")?;
    }
    let delete = f
        .app
        .run(&Ctx::user(f.manager), |tx| tx.delete(WORK, &[f.work]));
    reject(&f.app, &before, delete, true, "권한")
}

#[test]
fn case_16_work_and_configuration_roles() -> Res<()> {
    let f = fixture()?;
    let before = dump(&f.app)?;
    for action in [REVIEW, FINISH, CANCEL] {
        let result = f.app.run(&Ctx::user(f.buyer), |tx| {
            tx.run_action(WORK, action, &[f.work], &Vals::new())
        });
        reject(&f.app, &before, result, true, "권한")?;
    }
    let created = f.app.run(&Ctx::user(f.buyer), |tx| {
        tx.create(WORK, vals! { "name" => "금지", "bom_id" => f.bom })
    });
    reject(&f.app, &before, created, true, "권한")?;
    let changed = f.app.run(&Ctx::user(f.clerk), |tx| {
        tx.set(BOM, f.bom, "product_qty", 7)
    });
    reject(&f.app, &before, changed, true, "권한")?;
    f.app.run(&Ctx::user(f.buyer), |tx| {
        assert_eq!(tx.text(WORK, f.work, "name")?, "배합 작업");
        Ok(())
    })?;
    f.app.run(&Ctx::user(f.manager), |tx| {
        let default = tx.xid(CLEARING_SEED)?;
        assert_eq!(tx.link(BOM, f.bom, COUNTER)?, Some(default));
        tx.set(BOM, f.bom, COUNTER, Value::Null)
    })?;
    let before = dump(&f.app)?;
    reject(
        &f.app,
        &before,
        finish(&f, &review(&f)?),
        false,
        "배합표에서 제조 정산 계정",
    )?;
    f.app.run(&Ctx::user(f.manager), |tx| {
        let default = tx.xid(CLEARING_SEED)?;
        tx.set(BOM, f.bom, COUNTER, default)
    })?;
    f.app.run(&Ctx::user(f.clerk), |tx| {
        assert!(!tx.has_group("account.user")?);
        Ok(())
    })?;
    run(&f)
}

#[test]
fn case_17_review_stales_on_effective_quantities() -> Res<()> {
    let f = fixture()?;
    let args = review(&f)?;
    f.app.run(&Ctx::user(f.manager), |tx| {
        let raw = one(&tx.links(BOM, f.bom, "material_ids")?)?;
        tx.set(MATERIAL, raw, "quantity", 8)?;
        tx.set(BOM, f.bom, "product_qty", 4)
    })?;
    let before = dump(&f.app)?;
    reject(
        &f.app,
        &before,
        finish(&f, &args),
        false,
        "다시 확인하십시오",
    )?;
    run(&f)?;
    f.app.run(&Ctx::system(), |tx| made(tx, &f, 8, 4, 10000))
}

#[test]
fn case_18_review_does_not_freeze_cost() -> Res<()> {
    let f = fixture()?;
    let mut page = Browser::of(&f.app, f.clerk)?;
    page.visit(&format!("form/{}/{}", WORK, f.work))?;
    page.press("main", "run_finish", "action", &[])?;
    assert!(page.has("dialog"));
    let review_text = page.data("dialog", "").to_string();
    assert!(!review_text.contains("원가"));
    assert!(!review_text.contains("7500"));
    f.app
        .run(&Ctx::system(), |tx| revalue(tx, f.raw, 1500, 3000))?;
    page.press("dialog", "run_finish_confirm", "action", &[])?;
    assert!(!page.has("dialog"));
    f.app.run(&Ctx::system(), |tx| {
        made(tx, &f, 6, 3, 9000)?;
        clearing(tx, 9000)
    })
}

#[test]
fn case_19_requires_the_reviewed_order_and_values() -> Res<()> {
    let f = fixture()?;
    let before = dump(&f.app)?;
    reject(
        &f.app,
        &before,
        finish(&f, &Vals::new()),
        false,
        "먼저 내용을 확인하십시오",
    )?;
    let other = f.app.run(&Ctx::user(f.clerk), |tx| {
        tx.create(
            WORK,
            vals! { "name" => "다른 가상 작업", "bom_id" => f.bom },
        )
    })?;
    let original = review(&f)?;
    let before = dump(&f.app)?;
    let wrong_document = f.app.run(&Ctx::user(f.clerk), |tx| {
        tx.run_action(WORK, FINISH, &[other], &original)
    });
    if wrong_document.is_ok() {
        let changed = dump(&f.app)? != before;
        return Err(Error::Bug(format!(
            "검토한 지시와 완료 대상이 달랐는데 승인되었습니다. 저장 자료 변경: {changed}"
        )));
    }
    reject(&f.app, &before, wrong_document, false, "확인")
}

#[test]
fn case_20_21_trace_and_account_visibility() -> Res<()> {
    let f = fixture()?;
    run(&f)?;
    let links = f.app.run(&Ctx::system(), |tx| {
        made(tx, &f, 6, 3, 7500)?;
        let mut links = Vec::new();
        for goods in [f.raw, f.product] {
            let row = row(tx, f.work, goods)?;
            let transfer = reference(tx, value::MODEL, row, "transfer_id")?;
            let movement = reference(tx, value::MODEL, row, "move_id")?;
            assert_eq!(tx.link(moves::MODEL, movement, WORK_LINK)?, Some(f.work));
            let entry = reference(tx, value::MODEL, row, "entry_id")?;
            assert_eq!(tx.links(entry::MODEL, entry, "stock_value_ids")?, vec![row]);
            links.push((transfer, entry));
        }
        Ok(links)
    })?;
    let accountant = user(
        &f.app,
        "warehouse-reader",
        &[app_stock::USER, app_account::READER],
    )?;
    for (transfer, entry) in links {
        f.app.run(&Ctx::user(f.buyer), |tx| {
            assert!(tx.may_record(transfer::MODEL, transfer, Access::Read)?);
            assert!(!tx.may_record(entry::MODEL, entry, Access::Read)?);
            assert!(!tx.may_see(value::MODEL, "entry_id")?);
            Ok(())
        })?;
        f.app.run(&Ctx::user(accountant), |tx| {
            assert!(tx.may_record(entry::MODEL, entry, Access::Read)?);
            assert!(tx.may_see(value::MODEL, "entry_id")?);
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn case_20_zero_amount_still_has_stock_trace() -> Res<()> {
    let f = setup(open_file(&[])?, &[(12, 0)], 6)?;
    run(&f)?;
    f.app.run(&Ctx::system(), |tx| {
        made(tx, &f, 6, 3, 0)?;
        for goods in [f.raw, f.product] {
            let row = row(tx, f.work, goods)?;
            assert_eq!(tx.link(value::MODEL, row, "entry_id")?, None);
        }
        clearing(tx, 0)
    })
}

#[test]
fn case_22_warehouse_cannot_return_manufacturing_moves() -> Res<()> {
    let f = fixture()?;
    run(&f)?;
    let legs = f.app.run(&Ctx::system(), |tx| {
        let mut legs = Vec::new();
        for goods in [f.raw, f.product] {
            let row = row(tx, f.work, goods)?;
            legs.push((
                reference(tx, value::MODEL, row, "transfer_id")?,
                reference(tx, value::MODEL, row, "move_id")?,
            ));
        }
        Ok(legs)
    })?;
    for (transfer, movement) in legs {
        let before = dump(&f.app)?;
        let direct = f.app.run(&Ctx::user(f.buyer), |tx| {
            returns::create(tx, transfer, &[(movement, Dec::ONE)])
        });
        reject(
            &f.app,
            &before,
            direct,
            false,
            "제조 입출고는 반품할 수 없습니다",
        )?;
        let mut page = Browser::of(&f.app, f.buyer)?;
        page.visit(&format!("form/{}/{}", transfer::MODEL, transfer))?;
        page.press("main", "run_return", "action", &[])?;
        assert!(page.has("dialog"));
        page.press("dialog", "run_return", "action", &[])?;
        assert!(
            page.data("dialog", "/notice")
                .to_string()
                .contains("제조 입출고는 반품할 수 없습니다")
        );
        assert_eq!(dump(&f.app)?, before);
    }
    Ok(())
}

fn folder_bytes(folder: &Path) -> Res<Vec<(PathBuf, Vec<u8>)>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            out.push((PathBuf::from(entry.file_name()), fs::read(entry.path())?));
        }
    }
    out.sort();
    Ok(out)
}

#[test]
fn case_23_upgrade_then_refuse_removal_without_touching_files() -> Res<()> {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("manufacturing-23-{}", std::process::id()));
    if path.exists() {
        fs::remove_dir_all(&path)?;
    }
    let base = open_in(standard::MODULES, &path)?;
    let existing = base.run(&Ctx::system(), |tx| {
        tx.create("res.partner", vals! { "name" => "기존 거래처" })
    })?;
    drop(base);
    let names = standard::names_of(standard::MODULES)?;
    let base = Base {
        modules: standard::MODULES,
        names: &names,
    };
    let dir = path.join(store::FOLDER);
    let pkg = dir.join("manufacturing.mod");
    fs::create_dir_all(&dir)?;
    fs::write(&pkg, PACKAGE)?;
    let initial = store::load(&base, &path, &[])?;
    assert!(!initial.registry.has_model(WORK));
    let sum = to_hex(&sha256(PACKAGE.as_bytes()));
    let approved = store::load(&base, &path, &[("manufacturing".to_string(), sum)])?;
    assert!(approved.registry.has_model(WORK));
    approved.approvals.save(&path)?;
    let f = setup(
        open_with(approved.registry, approved.channels, Some(&path))?,
        &[(12, 1250)],
        6,
    )?;
    run(&f)?;
    let work = f.work;
    let product = f.product;
    drop(f);
    fs::remove_file(&pkg)?;
    let before = folder_bytes(&path)?;
    let missing = store::load(&base, &path, &[]);
    assert!(matches!(missing, Err(error) if error.user_message().contains("파일이 없습니다")));
    assert_eq!(folder_bytes(&path)?, before);
    fs::write(&pkg, PACKAGE)?;
    let approval_path = path.join(store::APPROVALS);
    let saved = fs::read(&approval_path)?;
    fs::remove_file(&approval_path)?;
    let before = folder_bytes(&path)?;
    let without_approval = store::load(&base, &path, &[])?;
    assert!(!without_approval.registry.has_model(WORK));
    match open_with(
        without_approval.registry,
        without_approval.channels,
        Some(&path),
    ) {
        Err(Error::Storage(message)) => assert!(message.contains("manufacturing"), "{message}"),
        Err(other) => return Err(Error::Bug(format!("모듈 제거 오류가 아닙니다: {other:?}"))),
        Ok(_) => {
            return Err(Error::Bug(
                "제조 자료를 둔 채 모듈을 뺄 수 있습니다.".to_string(),
            ));
        }
    }
    assert_eq!(folder_bytes(&path)?, before);
    assert_eq!(fs::read(&pkg)?, PACKAGE.as_bytes());
    fs::write(&approval_path, saved)?;
    let loaded = store::load(&base, &path, &[])?;
    let recovered = open_with(loaded.registry, loaded.channels, Some(&path))?;
    recovered.run(&Ctx::system(), |tx| {
        assert_eq!(tx.text("res.partner", existing, "name")?, "기존 거래처");
        assert_eq!(tx.text(WORK, work, "state")?, "done");
        stock(tx, product, 3, 7500)?;
        clearing(tx, 7500)
    })
}

/// Without anything from the tables of the platform: the flow of the work order itself leads to both journals.
#[test]
fn case_20_21_the_flow_leads_to_the_journals_of_who_may_see_them() -> Res<()> {
    let f = fixture()?;
    run(&f)?;
    let reader = user(
        &f.app,
        "flow-reader",
        &[app_stock::USER, app_account::READER],
    )?;
    let maker = user(&f.app, "flow-maker", &[USER])?;
    let journals = f.app.run(&Ctx::system(), |tx| {
        let mut found = Vec::new();
        for goods in [f.raw, f.product] {
            let value = row(tx, f.work, goods)?;
            found.push(reference(tx, value::MODEL, value, "entry_id")?);
        }
        Ok(found)
    })?;
    for (person, sees) in [(reader, true), (maker, false)] {
        let mut page = Browser::of(&f.app, person)?;
        page.visit(&format!("form/{}/{}", WORK, f.work))?;
        let flow = page.data("main", "/flow").to_string();
        for journal in &journals {
            let link = format!("form/{}/{journal}", entry::MODEL);
            assert_eq!(flow.contains(&link), sees, "{link} in {flow}");
        }
        assert_eq!(flow.contains("전표"), sees, "{flow}");
    }
    Ok(())
}

#[test]
fn case_20_work_moves_and_journals_have_clickable_links() -> Res<()> {
    let f = fixture()?;
    run(&f)?;
    let reader = user(
        &f.app,
        "trace-reader",
        &[app_stock::USER, app_account::READER],
    )?;
    let (transfer, journal) = f.app.run(&Ctx::system(), |tx| {
        let value = row(tx, f.work, f.product)?;
        Ok((
            reference(tx, value::MODEL, value, "transfer_id")?,
            reference(tx, value::MODEL, value, "entry_id")?,
        ))
    })?;
    let mut page = Browser::of(&f.app, reader)?;
    page.visit(&format!("form/{}/{}", WORK, f.work))?;
    assert!(
        page.data("main", "/flow")
            .to_string()
            .contains(&format!("form/{}/{transfer}", transfer::MODEL))
    );
    page.visit(&format!("form/{}/{transfer}", transfer::MODEL))?;
    assert!(
        page.data("main", "/flow")
            .to_string()
            .contains(&format!("form/{}/{}", WORK, f.work))
    );
    let value_table = need(page.component("main", "value_ids"), "입출고의 재고 평가 표")?;
    let journal_link = value_table.to_string().contains("form/account.move");
    page.visit(&format!("form/{}/{journal}", entry::MODEL))?;
    let book_table = need(
        page.component("main", "stock_value_ids"),
        "전표의 재고 평가 표",
    )?;
    let transfer_link = book_table.to_string().contains("form/stock.transfer");
    assert!(
        journal_link && transfer_link,
        "평가 표의 링크가 필요합니다. 입출고 → 전표: {journal_link}, 전표 → 입출고: {transfer_link}"
    );
    Ok(())
}

#[test]
fn multi_material_keeps_every_won() -> Res<()> {
    let f = setup(open_file(&[])?, &[(5, 1250)], 5)?;
    let additive = f.app.run(&Ctx::system(), |tx| {
        let id = product(tx, "첨가제", "MFG-ADD")?;
        receive(tx, id, 2, 500)?;
        Ok(id)
    })?;
    f.app.run(&Ctx::user(f.manager), |tx| {
        tx.create(
            MATERIAL,
            vals! { "bom_id" => f.bom, "product_id" => additive, "quantity" => 2 },
        )?;
        Ok(())
    })?;
    run(&f)?;
    f.app.run(&Ctx::system(), |tx| {
        let first = row(tx, f.work, f.raw)?;
        let second = row(tx, f.work, additive)?;
        let output = row(tx, f.work, f.product)?;
        assert_eq!(tx.dec(value::MODEL, first, "amount")?, Dec::from(-6250));
        assert_eq!(tx.dec(value::MODEL, second, "amount")?, Dec::from(-1000));
        assert_eq!(tx.dec(value::MODEL, output, "amount")?, Dec::from(7250));
        assert_eq!(
            tx.link(value::MODEL, first, "transfer_id")?,
            tx.link(value::MODEL, second, "transfer_id")?
        );
        stock(tx, f.raw, 0, 0)?;
        stock(tx, additive, 0, 0)?;
        stock(tx, f.product, 3, 7250)?;
        clearing(tx, 7250)
    })
}

#[test]
fn thirty_two_material_rows_complete_but_thirty_three_roll_back() -> Res<()> {
    let f = setup(open_file(&[])?, &[(32, 1250)], 1)?;
    f.app.run(&Ctx::user(f.manager), |tx| {
        for _ in 0..31 {
            tx.create(
                MATERIAL,
                vals! { "bom_id" => f.bom, "product_id" => f.raw, "quantity" => 1 },
            )?;
        }
        Ok(())
    })?;
    let before = dump(&f.app)?;
    let excessive = f.app.run(&Ctx::user(f.manager), |tx| {
        tx.create(
            MATERIAL,
            vals! { "bom_id" => f.bom, "product_id" => f.raw, "quantity" => 1 },
        )
    });
    reject(&f.app, &before, excessive, false, "32")?;

    let mut page = Browser::of(&f.app, f.clerk)?;
    page.visit(&format!("form/{WORK}/{}", f.work))?;
    page.press("main", "run_finish", "action", &[])?;
    assert!(page.has("dialog"));
    let data = page.data("dialog", "").to_string();
    assert_eq!(data.matches("\"소비\"").count(), 32);
    assert_eq!(data.matches("\"생산\"").count(), 1);
    page.press("dialog", "run_finish_confirm", "action", &[])?;
    assert!(!page.has("dialog"), "{}", page.data("dialog", "/notice"));
    f.app.run(&Ctx::system(), |tx| {
        let legs = tx.links(WORK, f.work, "transfer_ids")?;
        assert_eq!(legs.len(), 2);
        let issued = tx.search(
            value::MODEL,
            field("move_id.manufacturing_work_id")
                .eq(f.work)
                .and(field("product_id").eq(f.raw)),
        )?;
        assert_eq!(issued.len(), 32);
        assert_eq!(tx.sum(value::MODEL, &issued, "amount")?, Dec::from(-40000));
        stock(tx, f.raw, 0, 0)?;
        stock(tx, f.product, 3, 40000)?;
        clearing(tx, 40000)
    })
}

#[test]
fn a_hundred_completion_requests_have_only_one_effect() -> Res<()> {
    let f = fixture()?;
    let args = review(&f)?;
    finish(&f, &args)?;
    let before = dump(&f.app)?;
    for _ in 1..100 {
        reject(&f.app, &before, finish(&f, &args), false, "지금 상태")?;
    }
    f.app.run(&Ctx::system(), |tx| made(tx, &f, 6, 3, 7500))
}
