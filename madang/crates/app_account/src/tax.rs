//! Taxes. `mcalc::tax` does the sums; this is what it is asked with.

mod screens;

pub(crate) use screens::screens;

use crate::{MANAGER, account, entry, refuse, settings};
use app_base::{USER, company, partner, product};
use mbase::{Dec, Error, Res};
use mcalc::tax::{Tax, TaxAmount};
use mkernel::*;

pub const MODEL: &str = "account.tax";

/// For `Field::reads` of a computation with taxes.
pub const READS: &[&str] = &[
    MODEL,
    settings::MODEL,
    company::MODEL,
    partner::MODEL,
    product::MODEL,
    product::TEMPLATE,
];

const USES: [(&str, &str); 2] = [("sale", "매출"), ("purchase", "매입")];

const KINDS: [(&str, &str); 4] = [
    ("percent", "공급가액의 비율"),
    ("division", "합계 금액의 비율"),
    ("fixed", "수량마다 일정 금액"),
    ("group", "여러 세금 묶음"),
];

/// Where the sums go in the VAT return.
pub(crate) const VAT: [(&str, &str); 4] = [
    ("taxable", "과세"),
    ("zero", "영세율"),
    ("exempt", "면세"),
    ("none", "신고하지 않음"),
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "세금")
        .field("name", text("이름").required())
        .field("use", choice("쓰는 곳", &USES).required().default("sale"))
        .field(
            "kind",
            choice("계산 방법", &KINDS).required().default("percent"),
        )
        .field(
            "amount",
            decimal("세율 또는 금액")
                .digits(4)
                .help("비율이면 10은 10%입니다."),
        )
        .field(
            "member_ids",
            many2many("묶인 세금", MODEL)
                .limit_to(field("use").eq(this("use")).and(field("kind").ne("group"))),
        )
        .field(
            "price_included",
            boolean("단가에 포함").help("적은 단가에 이미 이 세금이 들어 있습니다."),
        )
        .field("affects_next", boolean("뒤 세금의 과세표준에 더하기"))
        .field("affected", boolean("앞 세금의 영향 받기").default(true))
        .field(
            "vat",
            choice("부가세 신고", &VAT).required().default("taxable"),
        )
        .field(
            "account_id",
            many2one("세금 계정", account::MODEL)
                .on_delete_restrict()
                .limit_to(account::usable("company_id")),
        )
        .field(
            "company_id",
            many2one("회사", company::MODEL).help("비워 두면 모든 회사가 함께 씁니다."),
        )
        .field("sequence", integer("순서").default(10))
        .field("active", boolean("사용").default(true))
        .order("use desc, sequence, id")
        .unique(
            &["name", "use", "company_id"],
            "'이름'이 같은 세금이 이미 있습니다.",
        )
        .constraint(
            &["kind", "amount", "account_id", "member_ids", "use"],
            check_kind,
        )
        .constraint(&["member_ids.kind", "member_ids.use"], check_members)
        .on_change(
            &[
                "use",
                "kind",
                "amount",
                "member_ids",
                "price_included",
                "affects_next",
                "affected",
                "vat",
                "account_id",
                "company_id",
                "sequence",
            ],
            keep_used,
        )
        .permit(USER, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies_or_shared())
        .done()
}

/// For `Field::limit_to` of taxes: those for `sale` or `purchase` that the company at `path` can use.
pub fn usable(kind: &str, path: &str) -> Domain {
    let own = field("company_id")
        .is_empty()
        .or(field("company_id").eq(this(path)));
    field("use").eq(kind).and(own)
}

/// The same for the items of a document whose company and kind are at `path`.
pub(crate) fn usable_by(path: &str) -> Domain {
    let own = field("company_id")
        .is_empty()
        .or(field("company_id").eq(this(&format!("{path}.company_id"))));
    field("use").eq(this(&format!("{path}.side"))).and(own)
}

/// Refuses an archived tax for something new.
pub(crate) fn check_used(tx: &mut Tx, id: i64) -> Res<()> {
    if tx.flag(MODEL, id, "active")? {
        return Ok(());
    }
    let name = tx.text(MODEL, id, "name")?;
    Err(Error::Invalid(format!(
        "보관한 세금입니다: {name}. '세금'을 다른 것으로 바꾸거나 세금 목록에서 되살려 주십시오."
    )))
}

/// The taxes as `mcalc::tax::Line` wants them.
pub fn engine(tx: &mut Tx, ids: &[i64]) -> Res<Vec<Tax>> {
    tx.sudo(|tx| {
        let mut taxes = Vec::new();
        for id in ids {
            let mut tax = single(tx, *id)?;
            if tx.text(MODEL, *id, "kind")? == "group" {
                let mut members = Vec::new();
                for member in tx.links(MODEL, *id, "member_ids")? {
                    members.push(single(tx, member)?);
                }
                tax.amount = TaxAmount::Group(members);
            }
            taxes.push(tax);
        }
        Ok(taxes)
    })
}

fn single(tx: &mut Tx, id: i64) -> Res<Tax> {
    let amount = tx.dec(MODEL, id, "amount")?;
    Ok(Tax {
        id,
        sequence: tx.int(MODEL, id, "sequence")?,
        amount: match tx.text(MODEL, id, "kind")?.as_str() {
            "division" => TaxAmount::Division(amount),
            "fixed" => TaxAmount::Fixed(amount),
            _ => TaxAmount::Percent(amount),
        },
        price_included: tx.flag(MODEL, id, "price_included")?,
        affects_next: tx.flag(MODEL, id, "affects_next")?,
        affected: tx.flag(MODEL, id, "affected")?,
    })
}

/// The taxes that a line gets by itself. `kind` is `sale` or `purchase`. What was agreed with the partner comes first,
/// then what the settings say for partners in other countries, then what the product has, and at last the settings of the
/// company. `product` and `partner` may be missing.
pub fn usual(
    tx: &mut Tx,
    kind: &str,
    company: i64,
    product: Option<i64>,
    partner: Option<i64>,
) -> Res<Vec<i64>> {
    let (name, abroad) = if kind == "sale" {
        ("sale_tax_ids", "sale_tax_abroad_ids")
    } else {
        ("purchase_tax_ids", "purchase_tax_abroad_ids")
    };
    tx.sudo(|tx| {
        let mut found = Vec::new();
        if let Some(partner) = partner {
            found = tx.links(partner::MODEL, partner, &format!("commercial_id.{name}"))?;
            found = of_company(tx, found, company)?;
            if found.is_empty() && is_abroad(tx, partner, company)? {
                let settings = settings::of(tx, company)?;
                return tx.links(settings::MODEL, settings, abroad);
            }
        }
        if let Some(product) = product
            && found.is_empty()
        {
            found = tx.links(product::MODEL, product, name)?;
            found = of_company(tx, found, company)?;
        }
        if found.is_empty() {
            let settings = settings::of(tx, company)?;
            found = tx.links(settings::MODEL, settings, name)?;
        }
        Ok(found)
    })
}

/// Whether we know that the partner is in another country.
fn is_abroad(tx: &mut Tx, partner: i64, company: i64) -> Res<bool> {
    let theirs = tx.link(partner::MODEL, partner, "commercial_id.country_id")?;
    let ours = tx.link(company::MODEL, company, "country_id")?;
    Ok(theirs.is_some() && ours.is_some() && theirs != ours)
}

/// A product that all companies share may have the taxes of each of them.
fn of_company(tx: &mut Tx, taxes: Vec<i64>, company: i64) -> Res<Vec<i64>> {
    let mut found = Vec::new();
    for tax in taxes {
        let own = tx.link(MODEL, tax, "company_id")?;
        if own.is_none_or(|own| own == company) && tx.flag(MODEL, tax, "active")? {
            found.push(tax);
        }
    }
    Ok(found)
}

fn check_kind(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let kind = tx.text(MODEL, *id, "kind")?;
        let amount = tx.dec(MODEL, *id, "amount")?;
        let has_members = !tx.links(MODEL, *id, "member_ids")?.is_empty();
        if (kind == "group") != has_members {
            return Err(refuse(if has_members {
                "'묶인 세금'은 여러 세금 묶음에만 정합니다."
            } else {
                "'묶인 세금'을 하나 이상 골라 주십시오."
            }));
        }
        if amount.is_negative() {
            return Err(refuse("'세율 또는 금액'은 0 이상이어야 합니다."));
        }
        let is_part = matches!(kind.as_str(), "percent" | "division");
        if is_part && amount >= Dec::from(100) {
            return Err(refuse("'세율 또는 금액'은 100%보다 작아야 합니다."));
        }
        if kind != "group" && tx.link(MODEL, *id, "account_id")?.is_none() {
            return Err(refuse("'세금 계정'을 정해 주십시오."));
        }
    }
    Ok(())
}

fn check_members(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = tx.text(MODEL, *id, "use")?;
        for member in tx.links(MODEL, *id, "member_ids")? {
            if tx.text(MODEL, member, "kind")? == "group" {
                return Err(refuse("'묶인 세금'에는 다른 묶음을 넣을 수 없습니다."));
            }
            if tx.text(MODEL, member, "use")? != own {
                return Err(refuse("'묶인 세금'은 쓰는 곳이 같아야 합니다."));
            }
        }
    }
    Ok(())
}

/// Reports and refunds of what is posted count on the tax as it was.
fn keep_used(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let used = field("tax_ids")
        .is_in(ids.to_vec())
        .or(field("tax_id").is_in(ids.to_vec()));
    let posted = field("state").eq("posted").and(used);
    if let Some(line) = tx.find(entry::LINE, posted)? {
        let entry = tx.text(entry::LINE, line, "move_id.name")?;
        return Err(Error::Invalid(format!(
            "전기된 전표({entry})에 쓰인 세금입니다. 새 세금을 만들고 이 세금은 보관해 주십시오."
        )));
    }
    Ok(())
}
