//! What a partner owes us and we owe it, and what was agreed about paying. Contacts have the terms of their company.

use crate::{MANAGER, READER, account, entry, refuse, settings, tax, term};
use app_base::currency;
use app_base::partner::{MODEL, may_buy, may_deliver};
use mbase::{Dec, Res};
use mkernel::*;
use mui::*;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let term = |label: &str| many2one(label, term::MODEL).on_delete_restrict();
    let account = |label: &str, kind: &str| {
        many2one(label, account::MODEL)
            .on_delete_restrict()
            .limit_to(field("type").eq(kind))
            .groups(&[READER])
            .help("비워 두면 회계 설정의 계정을 씁니다.")
    };
    let taxes = |label: &str, kind: &str, example: &str| {
        many2many(label, tax::MODEL)
            .limit_to(field("use").eq(kind))
            .copy()
            .help(&format!("정하면 상품의 세금 대신 씁니다. {example}"))
    };
    b.extend(MODEL)
        .field("payment_term_id", term("수금 조건"))
        .field("vendor_term_id", term("지급 조건"))
        .field(
            "receivable_id",
            account("받을 돈 계정", account::RECEIVABLE),
        )
        .field("payable_id", account("줄 돈 계정", account::PAYABLE))
        .field(
            "sale_tax_ids",
            taxes("매출 세금", "sale", "예: 수출 고객의 영세율"),
        )
        .field(
            "purchase_tax_ids",
            taxes("매입 세금", "purchase", "예: 면세 공급처"),
        )
        .field(
            "book_currency_id",
            many2one("장부 통화", currency::MODEL).compute(book_currency, &[]),
        )
        .field(
            "receivable",
            money("받을 돈", "book_currency_id")
                .compute(receivable, &["book_currency_id"])
                .groups(&[READER]),
        )
        .field(
            "payable",
            money("줄 돈", "book_currency_id")
                .compute(payable, &["book_currency_id"])
                .groups(&[READER]),
        )
        .on_change(&["parent_id"], keep_top)
        .action(
            Action::new("show_open", "미결 내역", show_open)
                .visible_when(field("parent_id").is_empty())
                .read_only()
                .groups(&[READER]),
        )
        .permit(MANAGER, "ru", Domain::All)
        .done()
}

pub(crate) fn screens(s: &mut Screens) {
    s.change_form(MODEL, |form| {
        form.change_section("terms", |terms| {
            [
                ("receivable", may_buy()),
                ("payable", may_deliver()),
                ("payment_term_id", may_buy()),
                ("vendor_term_id", may_deliver()),
                ("sale_tax_ids", may_buy()),
                ("purchase_tax_ids", may_deliver()),
                ("receivable_id", may_buy()),
                ("payable_id", may_deliver()),
            ]
            .into_iter()
            .fold(terms, |terms, (path, side)| {
                terms.item(Item::new(path).when(side))
            })
        })
    });
}

/// The account where we keep what this partner owes us, or what we owe it.
pub(crate) fn account(tx: &mut Tx, partner: i64, company: i64, is_sale: bool) -> Res<i64> {
    let (own, usual) = if is_sale {
        ("commercial_id.receivable_id", "receivable_id")
    } else {
        ("commercial_id.payable_id", "payable_id")
    };
    match tx.sudo(|tx| tx.link(MODEL, partner, own))? {
        Some(account) => Ok(account),
        None => settings::link(tx, company, usual),
    }
}

fn book_currency(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let currency = currency::default_currency(tx)?;
    for id in ids {
        tx.assign(MODEL, *id, "book_currency_id", currency.clone())?;
    }
    Ok(())
}

fn receivable(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    open_amounts(tx, ids, account::RECEIVABLE, "receivable")
}

fn payable(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    open_amounts(tx, ids, account::PAYABLE, "payable")
}

fn open_amounts(tx: &mut Tx, ids: &[i64], kind: &str, name: &str) -> Res<()> {
    let company = tx.company();
    let wanted = field("is_open")
        .eq(true)
        .and(field("company_id").eq(company))
        .and(field("account_type").eq(kind))
        .and(field("partner_id").is_in(ids.to_vec()));
    let groups = tx.group(entry::LINE, wanted, &["partner_id"], &["residual"])?;
    for id in ids {
        let mut sum = Dec::ZERO;
        for group in &groups {
            if group.keys.first().and_then(|key| key.as_ref_id()) == Some(*id) {
                sum = group.sums.first().copied().unwrap_or(Dec::ZERO);
            }
        }
        if kind == account::PAYABLE {
            sum = sum.neg()?;
        }
        tx.assign(MODEL, *id, name, sum)?;
    }
    Ok(())
}

/// Entries hold the partner at the top. If that one moves below another, its accounts would split in two.
fn keep_top(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let used = field("partner_id").is_in(ids.to_vec());
    if tx.count(entry::LINE, used)? > 0 {
        return Err(refuse(
            "전표가 있는 거래처는 다른 회사에 속하게 할 수 없습니다.",
        ));
    }
    Ok(())
}

fn show_open(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let [id] = ids else {
        return Err(refuse("한 거래처씩 열어 주십시오."));
    };
    let types = [account::RECEIVABLE, account::PAYABLE];
    Ok(Outcome::OpenList {
        model: entry::LINE.to_string(),
        domain: field("is_open")
            .eq(true)
            .and(field("account_type").is_in(types))
            .and(field("partner_id").eq(*id)),
        title: format!("{} 미결 내역", tx.label(MODEL, *id)?),
    })
}
