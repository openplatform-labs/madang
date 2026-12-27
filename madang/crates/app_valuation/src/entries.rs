//! One entry for each change of the value of the stock.

use crate::{must, side};
use app_account::category::{Purpose, account_for};
use app_account::{READER, account, entry, settings};
use app_base::product;
use app_stock::offers::TRANSFER;
use app_stock::value::{self, MODEL};
use app_stock::{MANAGER, moves, transfer};
use mbase::{Dec, Error, Res};
use mkernel::*;

/// The field of `account.move` that is set on the entries of this module.
pub const OWN: &str = "is_stock_entry";

/// The field of `account.move.line` with the product whose stock the line is about.
pub(crate) const PRODUCT: &str = "stock_product_id";

/// The field of `stock.move` with the account that another module wants opposite the stock.
pub const COUNTER: &str = "counter_account_id";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(entry::MODEL)
        .field(
            OWN,
            boolean("재고에서 생긴 전표")
                .readonly()
                .no_copy()
                .help("입출고나 실사가 저절로 만든 전표입니다."),
        )
        .on_change(&["state"], keep_posted)
        .before("reverse", keep)
        .done()?;
    b.extend(entry::LINE)
        .field(
            PRODUCT,
            many2one("재고 상품", product::MODEL)
                .on_delete_restrict()
                .readonly()
                .no_copy()
                .indexed(),
        )
        .done()?;
    b.extend(moves::MODEL)
        .field(
            COUNTER,
            many2one("상대 계정", account::MODEL)
                .on_delete_restrict()
                .readonly()
                .carried()
                .groups(&[READER])
                .help("물건이 오간 업무가 정한 계정입니다. 재고 계정의 반대쪽에 적습니다."),
        )
        .done()?;
    let counter = ArgKind::Link(account::MODEL.to_string());
    b.offer_more(TRANSFER, Arg::new("counter", counter).key(COUNTER));
    let readers = [MANAGER, READER];
    b.extend(MODEL)
        .field(
            "entry_id",
            many2one("전표", entry::MODEL)
                .on_delete_restrict()
                .readonly()
                .indexed()
                .groups(&[READER]),
        )
        .on_create(book)
        .permit(READER, "r", Domain::All)
        .done()?;
    b.extend(entry::MODEL)
        .field(
            "stock_value_ids",
            one2many("재고 금액 내역", MODEL, "entry_id").groups(&readers),
        )
        .done()?;
    for model in [moves::MODEL, transfer::MODEL] {
        b.extend(model)
            .change("value_ids", |f| f.groups(&readers))
            .done()?;
    }
    Ok(())
}

/// What to do with a kind of place that another module has added, when no account was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unknown {
    Refuse,
    /// For what happened before this module was there, when nobody could give an account.
    CostOfSales,
}

/// Where the other side of a change is booked.
fn counter(tx: &mut Tx, id: i64, product: i64, unknown: Unknown) -> Res<i64> {
    if let Some(account) = tx.link(MODEL, id, &format!("move_id.{COUNTER}"))? {
        if tx
            .find(product::CATEGORY, field("stock_id").eq(account))?
            .is_some()
        {
            let name = tx.label(account::MODEL, account)?;
            return Err(Error::Invalid(format!(
                "'{name}'은(는) 상품 분류의 재고 계정이라서 상대 계정으로 쓸 수 없습니다."
            )));
        }
        return Ok(account);
    }
    let purpose = match tx.text(MODEL, id, "kind")?.as_str() {
        "supplier" => Purpose::Transit,
        "loss" => Purpose::CountGap,
        "customer" | "revalue" => Purpose::CostOfSales,
        _ if unknown == Unknown::CostOfSales => Purpose::CostOfSales,
        _ => {
            return Err(Error::Invalid(
                "이 입출고에는 상대 계정이 없어 장부에 적을 수 없습니다. 물건을 쓴 업무의 화면에서 처리하십시오."
                    .to_string(),
            ));
        }
    };
    account_for(tx, product, purpose)
}

/// What a change does to the accounts. The first one is always that of the stock.
pub(crate) fn amounts(tx: &mut Tx, id: i64, unknown: Unknown) -> Res<Vec<(i64, Dec)>> {
    let product = must(tx.link(MODEL, id, "product_id")?, "상품")?;
    let amount = tx.dec(MODEL, id, "amount")?;
    let correction = tx.dec(MODEL, id, "correction")?;
    let mut found: Vec<(i64, Dec)> = Vec::new();
    for (side, amount) in [
        (Some(Purpose::Stock), amount.sub(correction)?),
        (None, amount.neg()?),
        (Some(Purpose::CostOfSales), correction),
    ] {
        if amount.is_zero() {
            continue;
        }
        let account = match side {
            Some(purpose) => account_for(tx, product, purpose)?,
            None => counter(tx, id, product, unknown)?,
        };
        match found.iter_mut().find(|(own, _)| *own == account) {
            Some((_, sum)) => *sum = sum.add(amount)?,
            None => found.push((account, amount)),
        }
    }
    found.retain(|(_, amount)| !amount.is_zero());
    Ok(found)
}

fn book(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let company = must(tx.link(MODEL, *id, "company_id")?, "회사")?;
        tx.in_company(Some(company), |tx| book_one(tx, *id, company))?;
    }
    Ok(())
}

fn book_one(tx: &mut Tx, id: i64, company: i64) -> Res<()> {
    let amounts = amounts(tx, id, Unknown::Refuse)?;
    if amounts.is_empty() {
        return Ok(());
    }
    let product = must(tx.link(MODEL, id, "product_id")?, "상품")?;
    let stock = account_for(tx, product, Purpose::Stock)?;
    let name = describe(tx, id, product)?;
    let partner = tx.link(MODEL, id, "partner_id.commercial_id")?;
    let mut lines = Vec::new();
    for (account, amount) in amounts {
        let line = side(account, amount, &name)?.set("partner_id", partner);
        lines.push(if account == stock {
            line.set(PRODUCT, product)
        } else {
            line
        });
    }
    let date = must(tx.date(MODEL, id, "date")?, "날짜")?;
    let vals = vals! {
        "company_id" => company,
        "date" => settings::open_day(tx, company, date)?,
        "partner_id" => partner,
        "origin" => ground(tx, id)?,
        OWN => true,
        "is_automatic" => true,
        "takes_back" => tx.link(MODEL, id, "move_id.return_of_id")?.is_some(),
    };
    let entry = entry::create_posted(tx, vals, lines)?;
    tx.set(MODEL, id, "entry_id", entry)
}

/// "입고: 도화지 10 개".
fn describe(tx: &mut Tx, id: i64, product: i64) -> Res<String> {
    let quantity = tx.dec(MODEL, id, "quantity")?;
    let kind = tx.text(MODEL, id, "kind")?;
    let own;
    let word = match (kind.as_str(), quantity.is_negative()) {
        ("supplier", false) => "입고",
        ("supplier", true) => "매입 반품",
        ("customer", true) => "출고",
        ("customer", false) => "매출 반품",
        ("revalue", _) => "원가 조정",
        ("loss", _) => "재고 조정",
        (_, is_out) => {
            own = format!(
                "{} {}",
                kind_label(tx, &kind)?,
                if is_out { "출고" } else { "입고" }
            );
            own.as_str()
        }
    };
    let name = tx.text(product::MODEL, product, "full_name")?;
    if quantity.is_zero() {
        return Ok(format!("{word}: {name}"));
    }
    let unit = tx.link_label(product::MODEL, product, "unit_id")?;
    Ok(format!("{word}: {name} {} {unit}", quantity.abs()?))
}

/// What the module that has added this kind of place calls it.
fn kind_label(tx: &mut Tx, kind: &str) -> Res<String> {
    let field = tx.registry().field(MODEL, "kind")?;
    let label = match &field.kind {
        Kind::Choice(options) => options.iter().find(|(code, _)| code == kind),
        _ => None,
    };
    Ok(label.map_or(String::new(), |(_, label)| label.clone()))
}

/// The transfer, or why somebody changed the value.
fn ground(tx: &mut Tx, id: i64) -> Res<String> {
    match tx.link(MODEL, id, "transfer_id")? {
        Some(transfer) => tx.text(transfer::MODEL, transfer, "name"),
        None => tx.text(value::MODEL, id, "note"),
    }
}

/// The stock would not agree with the books any more.
fn keep(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.flag(entry::MODEL, *id, OWN)? {
            return Err(Error::Invalid(
                "재고에서 저절로 생긴 전표는 되돌릴 수 없습니다. 반품이나 실사로 재고를 고치십시오."
                    .to_string(),
            ));
        }
    }
    Ok(())
}

fn keep_posted(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let mut opened = Vec::new();
    for id in ids {
        if tx.text(entry::MODEL, *id, "state")? != "posted" {
            opened.push(*id);
        }
    }
    keep(tx, &opened)
}
