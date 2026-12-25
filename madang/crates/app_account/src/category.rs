//! The accounts of product categories. A category without an account of its own uses that of the one above.

use crate::{MANAGER, READER, account};
use app_base::product;
use mbase::{Error, Res};
use mkernel::*;
use mui::*;

/// For `Field::reads` of a computation that looks for an account.
pub const READS: &[&str] = &[product::MODEL, product::TEMPLATE, product::CATEGORY];

/// What an account is used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Revenue,
    Expense,
    /// What the goods in stock are worth.
    Stock,
    /// Goods that are received but not billed, or billed but not received.
    Transit,
    CostOfSales,
    /// What a count found too much or too little, and what was thrown away.
    CountGap,
    /// The difference between the price of the order and that of the bill.
    PriceGap,
}

const ALL: [Purpose; 7] = [
    Purpose::Revenue,
    Purpose::Expense,
    Purpose::Stock,
    Purpose::Transit,
    Purpose::CostOfSales,
    Purpose::CountGap,
    Purpose::PriceGap,
];

impl Purpose {
    /// The name of the field on `product.category`.
    pub fn field(&self) -> &'static str {
        match self {
            Purpose::Revenue => "revenue_id",
            Purpose::Expense => "expense_id",
            Purpose::Stock => "stock_id",
            Purpose::Transit => "transit_id",
            Purpose::CostOfSales => "cost_of_sales_id",
            Purpose::CountGap => "count_gap_id",
            Purpose::PriceGap => "price_gap_id",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Purpose::Revenue => "매출 계정",
            Purpose::Expense => "비용 계정",
            Purpose::Stock => "재고 계정",
            Purpose::Transit => "미착 정산 계정",
            Purpose::CostOfSales => "매출원가 계정",
            Purpose::CountGap => "재고 차이 계정",
            Purpose::PriceGap => "매입 가격 차이 계정",
        }
    }

    fn types(&self) -> &'static [&'static str] {
        match self {
            Purpose::Revenue => &["revenue", "other_income"],
            Purpose::Stock => &["inventory", "current_asset"],
            Purpose::Transit => &["current_asset", "current_liability"],
            Purpose::Expense | Purpose::CostOfSales | Purpose::CountGap | Purpose::PriceGap => {
                &["cost_of_sales", "expense", "other_expense"]
            }
        }
    }
}

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let mut category = b.extend(product::CATEGORY);
    for purpose in ALL {
        let account = many2one(purpose.label(), account::MODEL)
            .on_delete_restrict()
            .limit_to(field("type").is_in(account::owned(purpose.types())))
            .groups(&[READER]);
        category = category.field(purpose.field(), account);
    }
    category.permit(MANAGER, "ru", Domain::All).done()
}

pub(crate) fn screens(s: &mut Screens) {
    let fields: Vec<&str> = ALL.iter().map(|purpose| purpose.field()).collect();
    s.change_form(product::CATEGORY, |form| {
        form.section(
            Section::new("accounts", "계정과목")
                .note("비워 두면 상위 분류의 계정을 씁니다.")
                .groups(&[READER])
                .fields(&fields),
        )
    });
}

/// The account of a category for this purpose, its own or that of the nearest one above.
pub fn find(tx: &mut Tx, category: i64, purpose: Purpose) -> Res<Option<i64>> {
    tx.sudo(|tx| {
        for category in product::category_path(tx, category)? {
            let account = tx.link(product::CATEGORY, category, purpose.field())?;
            if account.is_some() {
                return Ok(account);
            }
        }
        Ok(None)
    })
}

/// The same for a product.
pub fn find_for(tx: &mut Tx, product: i64, purpose: Purpose) -> Res<Option<i64>> {
    let category = tx.sudo(|tx| tx.link(product::MODEL, product, "category_id"))?;
    match category {
        Some(category) => find(tx, category, purpose),
        None => Ok(None),
    }
}

/// The account for this purpose. If there is none, the message says where to set it.
pub fn account_for(tx: &mut Tx, product: i64, purpose: Purpose) -> Res<i64> {
    if let Some(account) = find_for(tx, product, purpose)? {
        return Ok(account);
    }
    let category = tx.sudo(|tx| tx.link_label(product::MODEL, product, "category_id"))?;
    Err(Error::Invalid(format!(
        "상품 분류 '{category}'에 {}이 없습니다. 분류나 그 상위 분류에 정해 주십시오.",
        purpose.label()
    )))
}
