//! Price, amounts and margin of a line.

use super::{ITEM, MODEL, price, secret};
use crate::order;
use app_base::{currency, pricelist, unit};
use mbase::{Dec, Res, Round};
use mkernel::*;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    let amount = |label: &str| money(label, "currency_id").stored();
    let book = |label: &str| money(label, "company_currency_id").stored();
    let mut price_reads = vec!["order_id.company_id"];
    price_reads.extend_from_slice(pricelist::READS);
    let mut book_reads = vec!["order_id.company_id"];
    book_reads.extend_from_slice(currency::READS);
    b.extend(MODEL)
        .field("unit_price", decimal("단가").digits(4).stored().editable())
        .field("discount", decimal("할인(%)").digits(2).stored().editable())
        .field(
            "priced_for",
            text("가격을 정한 상품과 단위").help("비어 있으면 가격표를 따릅니다."),
        )
        .compute_reading(
            &["unit_price", "discount"],
            price::usual,
            &[
                "kind",
                "product_id",
                "unit_id",
                "quantity",
                "option_ids",
                "priced_for",
                "order_id.pricelist_id",
                "order_id.currency_id",
                "order_id.date",
            ],
            &price_reads,
        )
        .field("untaxed", amount("공급가액"))
        .field("tax", amount("세액"))
        .field("total", amount("합계"))
        .compute_reading(
            &["untaxed", "tax", "total"],
            order::of_lines,
            order::DEPENDS,
            order::READS,
        )
        .field(
            "book_untaxed",
            book("공급가액(회사 통화)")
                .compute(
                    book_untaxed,
                    &["untaxed", "order_id.currency_id", "order_id.date"],
                )
                .reads(&["order_id.company_id"])
                .reads(currency::READS),
        )
        .field(
            "unit_cost",
            secret(
                decimal("원가")
                    .digits(4)
                    .compute(price::unit_cost, &["product_id", "unit_id"])
                    .reads(&[
                        "product_id.cost",
                        "product_id.unit_id",
                        "order_id.date",
                        "order_id.currency_id",
                        "order_id.company_id.currency_id",
                    ])
                    .reads(unit::READS)
                    .reads(currency::READS)
                    .stored()
                    .editable()
                    .help("주문의 통화로, 이 줄의 단위 하나의 값입니다."),
            ),
        )
        .field("margin", secret(amount("이익")))
        .field("book_margin", secret(book("이익(회사 통화)")))
        .compute_reading(
            &["margin", "book_margin"],
            margin,
            &[
                "kind",
                "untaxed",
                "unit_cost",
                "quantity",
                "order_id.currency_id",
                "order_id.date",
            ],
            &book_reads,
        )
        .done()
}

fn book_untaxed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let untaxed = tx.dec(MODEL, *id, "untaxed")?;
        let booked = booked(tx, *id, untaxed)?;
        tx.assign(MODEL, *id, "book_untaxed", booked)?;
    }
    Ok(())
}

fn margin(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut margin = Dec::ZERO;
        let currency = tx.link(MODEL, *id, "order_id.currency_id")?;
        if let Some(currency) = currency
            && tx.text(MODEL, *id, "kind")? == ITEM
        {
            let cost = tx.dec(MODEL, *id, "unit_cost")?;
            let cost = cost.mul(tx.dec(MODEL, *id, "quantity")?)?;
            let step = currency::step(tx, currency)?;
            let cost = cost.round_step(step, Round::HalfUp)?;
            margin = tx.dec(MODEL, *id, "untaxed")?.sub(cost)?;
        }
        let booked = booked(tx, *id, margin)?;
        tx.assign(MODEL, *id, "margin", margin)?;
        tx.assign(MODEL, *id, "book_margin", booked)?;
    }
    Ok(())
}

/// The amount in the currency of the books, at the rate of the day of the quotation.
fn booked(tx: &mut Tx, id: i64, amount: Dec) -> Res<Dec> {
    let company = tx.link(MODEL, id, "order_id.company_id")?;
    let currency = tx.link(MODEL, id, "order_id.currency_id")?;
    let date = tx.date(MODEL, id, "order_id.date")?.unwrap_or(tx.today());
    match currency {
        Some(currency) if !amount.is_zero() => tx.in_company(company, |tx| {
            let own = currency::of_company(tx)?;
            currency::convert(tx, amount, currency, own, date)
        }),
        _ => Ok(Dec::ZERO),
    }
}
