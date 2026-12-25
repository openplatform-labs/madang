//! Price lists. `price` is the one place where a selling price comes from.

mod add_rule;
mod price;
mod report;
mod rule;
mod screens;
mod seed;

pub use price::{Want, currency_of, for_partner, price};
pub(crate) use screens::screens;

use crate::partner::{follow, must_follow};
use crate::{PRODUCT_MANAGER, SYSTEM, USER, company, country, currency, partner, product, unit};
use mbase::Res;
use mkernel::*;

pub const MODEL: &str = "product.pricelist";
pub(crate) const RULES: &str = "product.pricelist.item";

/// For `Field::reads` of a computation that asks for a price.
pub const READS: &[&str] = &[
    MODEL,
    RULES,
    product::MODEL,
    product::TEMPLATE,
    product::CATEGORY,
    product::OPTION,
    product::ATTRIBUTE,
    partner::MODEL,
    unit::MODEL,
    currency::MODEL,
    currency::RATES,
    company::MODEL,
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "가격표")
        .field("name", text("이름").required())
        .field(
            "currency_id",
            many2one("통화", currency::MODEL)
                .required()
                .default_with(currency::default_currency),
        )
        .field(
            "country_ids",
            many2many("국가", country::MODEL)
                .help("가격표를 정하지 않은 거래처 중 이 나라의 거래처가 씁니다."),
        )
        .field(
            "sequence",
            integer("순서")
                .default(10)
                .help("가격표를 정하지 않은 거래처는 숫자가 작은 것부터 씁니다."),
        )
        .field(
            "company_id",
            many2one("우리 회사", "res.company").help("비워 두면 모든 회사가 함께 씁니다."),
        )
        .field("active", boolean("사용").default(true))
        .field(
            "rule_ids",
            one2many("가격 규칙", RULES, "pricelist_id").copy(),
        )
        .order("sequence, id")
        .search_by(&["name"])
        .permit(USER, "r", Domain::All)
        .permit(PRODUCT_MANAGER, "crud", Domain::All)
        .permit(SYSTEM, "crud", Domain::All)
        .restrict("crud", in_my_companies_or_shared())
        .done()?;
    rule::register(b)?;
    add_rule::register(b)?;
    b.extend(partner::MODEL)
        .field(
            "pricelist_id",
            many2one("가격표", MODEL)
                .compute(follow_pricelist, &["parent_id.pricelist_id"])
                .stored()
                .editable()
                .recursive()
                .help("비워 두면 국가에 맞는 가격표를 씁니다."),
        )
        .constraint(&["parent_id", "pricelist_id"], check_pricelist)
        .done()?;
    b.seed(seed::seed);
    Ok(())
}

fn follow_pricelist(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    follow(tx, ids, &["pricelist_id"])
}

fn check_pricelist(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    must_follow(tx, ids, "pricelist_id")
}
