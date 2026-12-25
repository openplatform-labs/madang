//! What every installation starts with, and what a new company gets.

mod chart;

use crate::{MANAGER, READER, USER, account, journal, settings, tax, term};
use app_base::{company, product, user};
use mbase::{Dec, Res};
use mkernel::*;

pub(crate) fn seed(tx: &mut Tx) -> Res<()> {
    accounts(tx)?;
    taxes(tx)?;
    terms(tx)?;
    tx.seed_once("account.categories", categories)?;
    user::explain_groups(
        tx,
        &[
            (READER, "송장, 전표, 보고서를 보기만 합니다."),
            (USER, "송장, 전표, 수금과 지급을 적고 전기합니다."),
            (
                MANAGER,
                "계정과목, 분개장, 세금, 결제 조건을 정하고 기간을 마감합니다.",
            ),
        ],
    )?;
    for id in tx.page(company::MODEL, &Query::new(Domain::All).archived())? {
        company(tx, id)?;
    }
    tx.seed_once("account.admin", admin)
}

fn admin(tx: &mut Tx) -> Res<()> {
    user::give_admin(tx, &[MANAGER])
}

/// The seeded account with this code.
fn account_of(tx: &mut Tx, code: &str) -> Res<i64> {
    tx.xid(&format!("account.account/{code}"))
}

fn accounts(tx: &mut Tx) -> Res<()> {
    for (code, name, kind) in chart::ACCOUNTS {
        let mut vals = vals! { "code" => *code, "name" => *name, "type" => *kind };
        if chart::MATCHED.contains(code) {
            vals.put("can_match", true);
        }
        tx.seed(&format!("account.account/{code}"), account::MODEL, vals)?;
    }
    Ok(())
}

fn taxes(tx: &mut Tx) -> Res<()> {
    // Key, name, percent, how it is declared, whether the price has it.
    let rates = [
        ("standard", "과세 10%", 10, "taxable", false),
        ("zero", "영세율", 0, "zero", false),
        ("exempt", "면세", 0, "exempt", false),
        ("included", "과세 10% (단가 포함)", 10, "taxable", true),
    ];
    for (used, account) in [("sale", "2050"), ("purchase", "1160")] {
        let account = account_of(tx, account)?;
        let mut sequence = 0i64;
        for (key, name, percent, vat, is_included) in rates {
            sequence = sequence.saturating_add(10);
            let vals = vals! {
                "name" => name,
                "use" => used,
                "amount" => Dec::from(percent),
                "vat" => vat,
                "price_included" => is_included,
                "account_id" => account,
                "sequence" => sequence,
            };
            tx.seed(&format!("account.tax/{used}_{key}"), tax::MODEL, vals)?;
        }
    }
    Ok(())
}

fn terms(tx: &mut Tx) -> Res<()> {
    let whole = |due: &str, days: i32, day: i32| {
        vec![Cmd::Create(
            vals! { "due" => due, "days" => days, "day" => day },
        )]
    };
    let half = vec![
        Cmd::Create(vals! { "value" => 30, "sequence" => 1 }),
        Cmd::Create(vals! { "value" => 70, "days" => 30, "sequence" => 2 }),
    ];
    let terms = [
        ("now", "바로 결제", whole("days", 0, 0)),
        ("days_30", "30일 안에", whole("days", 30, 0)),
        (
            "next_month_end",
            "다음 달 말일",
            whole("next_month_end", 0, 0),
        ),
        (
            "next_month_10",
            "다음 달 10일",
            whole("next_month_day", 0, 10),
        ),
        ("split", "30% 먼저, 나머지 30일", half),
    ];
    let mut sequence = 0i64;
    for (key, name, lines) in terms {
        sequence = sequence.saturating_add(10);
        let vals = vals! { "name" => name, "sequence" => sequence, "line_ids" => lines };
        tx.seed(&format!("account.term/{key}"), term::MODEL, vals)?;
    }
    Ok(())
}

fn categories(tx: &mut Tx) -> Res<()> {
    for (key, accounts) in [
        ("base.category/goods", chart::GOODS),
        ("base.category/service", chart::SERVICES),
    ] {
        let category = tx.xid(key)?;
        let mut vals = Vals::new();
        for (name, code) in accounts {
            vals.put(name, account_of(tx, code)?);
        }
        tx.write(product::CATEGORY, &[category], vals)?;
    }
    Ok(())
}

/// Journals and settings of a company that doesn't have them yet.
pub(crate) fn company(tx: &mut Tx, company: i64) -> Res<()> {
    let own = field("company_id").eq(company);
    if tx.count(settings::MODEL, own)? > 0 {
        return Ok(());
    }
    // Name, type, code of its numbers, that of its refunds, account.
    let journals = [
        ("매출", "sale", "SI", "SR", ""),
        ("매입", "purchase", "PB", "PR", ""),
        ("보통예금", "bank", "BK", "", "1020"),
        ("현금", "cash", "CS", "", "1010"),
        ("일반", "general", "GJ", "", ""),
        ("환차", "general", "FX", "", ""),
    ];
    let mut made = Vec::new();
    let mut sequence = 0i64;
    for (name, kind, code, refund_code, account) in journals {
        sequence = sequence.saturating_add(10);
        let mut vals = vals! {
            "name" => name,
            "type" => kind,
            "code" => code,
            "refund_code" => refund_code,
            "company_id" => company,
            "sequence" => sequence,
        };
        if !account.is_empty() {
            vals.put("account_id", account_of(tx, account)?);
        }
        made.push(tx.create(journal::MODEL, vals)?);
    }
    let mut vals = vals! {
        "company_id" => company,
        "sale_tax_ids" => vec![tx.xid("account.tax/sale_standard")?],
        "purchase_tax_ids" => vec![tx.xid("account.tax/purchase_standard")?],
        "sale_tax_abroad_ids" => vec![tx.xid("account.tax/sale_zero")?],
        "general_journal_id" => made.get(4).copied(),
        "exchange_journal_id" => made.get(5).copied(),
    };
    for (name, code) in chart::SETTINGS {
        vals.put(name, account_of(tx, code)?);
    }
    tx.create(settings::MODEL, vals)?;
    Ok(())
}
