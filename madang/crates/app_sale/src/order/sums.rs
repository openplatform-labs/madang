//! What the lines of an order come to. Taxes may be rounded for the order as a whole, so one line can't be computed
//! without the others.

use super::{CONFIRMED, MODEL, items};
use crate::{billing, deposit, line};
use app_account::{entry, settings, tax};
use app_base::currency;
use app_crm::MANAGER;
use mbase::{Dec, Res};
use mcalc::tax::{Document, Line, Rounding, Tax, compute, part_of};
use mkernel::*;
use std::collections::{BTreeMap, BTreeSet};

/// What the amounts of a line follow from.
pub(crate) const DEPENDS: &[&str] = &[
    "kind",
    "order_id.currency_id",
    "order_id.company_id.account_settings_ids.tax_rounding",
    "order_id.line_ids.kind",
    "order_id.line_ids.sequence",
    "order_id.line_ids.quantity",
    "order_id.line_ids.unit_price",
    "order_id.line_ids.discount",
    "order_id.line_ids.tax_ids.kind",
    "order_id.line_ids.tax_ids.amount",
    "order_id.line_ids.tax_ids.price_included",
    "order_id.line_ids.tax_ids.affects_next",
    "order_id.line_ids.tax_ids.affected",
    "order_id.line_ids.tax_ids.sequence",
    "order_id.line_ids.tax_ids.member_ids.amount",
    "order_id.line_ids.tax_ids.member_ids.sequence",
];

pub(crate) const READS: &[&str] = &[currency::MODEL, settings::MODEL, tax::MODEL];

pub(super) fn register(b: &mut Builder) -> Res<()> {
    let amount = |label: &str| money(label, "currency_id");
    let book = |label: &str| money(label, "company_currency_id").stored();
    b.extend(MODEL)
        .field("line_ids", one2many("품목", line::MODEL, "order_id").copy())
        .field(
            "progress_ids",
            many2many("출고와 청구", line::MODEL)
                .compute(progress, &["line_ids.kind", "line_ids.sequence"])
                .help("제목과 메모를 뺀 품목입니다."),
        )
        .field(
            "deposit_ids",
            one2many("선급금", deposit::MODEL, "order_id"),
        )
        .field(
            "item_ids",
            one2many("송장 품목", entry::LINE, "sale_order_id"),
        )
        .field("untaxed", amount("공급가액").stored())
        .field("tax", amount("세액").stored())
        .field("total", amount("합계").stored().tracked())
        .compute(
            &["untaxed", "tax", "total"],
            totals,
            &["line_ids.untaxed", "line_ids.tax", "line_ids.total"],
        )
        .field(
            "book_untaxed",
            book("공급가액(회사 통화)").compute(book_untaxed, &["line_ids.book_untaxed"]),
        )
        .field(
            "margin",
            amount("이익")
                .stored()
                .groups(&[MANAGER])
                .help("공급가액에서 원가를 뺀 금액입니다."),
        )
        .field(
            "margin_percent",
            decimal("이익률(%)").digits(1).stored().groups(&[MANAGER]),
        )
        .field("book_margin", book("이익(회사 통화)").groups(&[MANAGER]))
        .compute(
            &["margin", "margin_percent", "book_margin"],
            margins,
            &["untaxed", "line_ids.margin", "line_ids.book_margin"],
        )
        .field(
            "delivery_state",
            choice("출고", &super::DELIVERY).stored().indexed(),
        )
        .field("has_missing", boolean("출고 계획 없음").stored().indexed())
        .compute(
            &["delivery_state", "has_missing"],
            delivery_state,
            &[
                "state",
                "line_ids.kind",
                "line_ids.is_goods",
                "line_ids.quantity",
                "line_ids.delivered",
                "line_ids.returned",
                "line_ids.missing",
            ],
        )
        .field(
            "deposit_open",
            amount("남은 선급금")
                .compute(deposit_open, &["deposit_ids.open"])
                .stored()
                .help("청구한 선급금에서 송장으로 이미 뺀 금액을 뺀 것입니다."),
        )
        .field(
            "invoiced_total",
            amount("청구한 금액")
                .compute(
                    invoiced_total,
                    &["item_ids.total", "item_ids.state", "item_ids.move_kind"],
                )
                .stored()
                .help("취소하지 않은 송장에서 환불을 뺀 금액입니다."),
        )
        .field(
            "invoice_state",
            choice("청구", &super::INVOICING).stored().indexed(),
        )
        .field(
            "to_invoice_total",
            amount("청구할 금액")
                .stored()
                .help("지금 청구할 수 있는 금액입니다. 마지막 송장에서는 선급금을 뺍니다."),
        )
        .compute_reading(
            &["invoice_state", "to_invoice_total"],
            invoicing,
            &[
                "state",
                "is_closed",
                "total",
                "deposit_open",
                "line_ids.kind",
                "line_ids.quantity",
                "line_ids.invoiced",
                "line_ids.expected",
                "line_ids.to_invoice",
                "line_ids.invoice_rule",
                "line_ids.invoiced_amount",
                "line_ids.open_amount",
                "line_ids.is_claimed",
                "line_ids.total",
            ],
            &[
                "line_ids.unit_price",
                "line_ids.discount",
                "line_ids.tax_ids",
                "line_ids.sequence",
                "line_ids.currency_id",
                "currency_id",
                "company_id",
                currency::MODEL,
                settings::MODEL,
                tax::MODEL,
            ],
        )
        .done()
}

/// One line for the computation of taxes.
#[derive(Debug, Clone)]
pub(crate) struct Priced {
    pub id: i64,
    pub calc: Line,
}

impl Priced {
    /// The line for so much of it: a quantity, or money if it is invoiced by its amount.
    pub fn part(&self, tx: &mut Tx, much: Dec, step: Dec) -> Res<Line> {
        if !much.is_zero() && line::is_by_amount(tx, self.id)? {
            return part_of(&self.calc, much, step);
        }
        Ok(Line {
            quantity: much,
            ..self.calc.clone()
        })
    }
}

/// The items of an order that have amounts, in their order.
pub(crate) fn priced(tx: &mut Tx, order: i64) -> Res<Vec<Priced>> {
    let mut found = Vec::new();
    let mut known: BTreeMap<Vec<i64>, Vec<Tax>> = BTreeMap::new();
    for id in items(tx, order)? {
        let taxes = tx.links(line::MODEL, id, "tax_ids")?;
        let engine = match known.get(&taxes) {
            Some(engine) => engine.clone(),
            None => {
                let engine = tax::engine(tx, &taxes)?;
                known.insert(taxes, engine.clone());
                engine
            }
        };
        let calc = Line {
            unit_price: tx.dec(line::MODEL, id, "unit_price")?,
            quantity: tx.dec(line::MODEL, id, "quantity")?,
            discount: tx.dec(line::MODEL, id, "discount")?,
            taxes: engine,
        };
        found.push(Priced { id, calc });
    }
    Ok(found)
}

/// How the amounts of an order are rounded: once for each line or for all together, and to which step.
pub(crate) fn rounding(tx: &mut Tx, order: i64) -> Res<Option<(Rounding, Dec)>> {
    let company = tx.link(MODEL, order, "company_id")?;
    let currency = tx.link(MODEL, order, "currency_id")?;
    let (Some(company), Some(currency)) = (company, currency) else {
        return Ok(None);
    };
    let step = currency::step(tx, currency)?;
    Ok(Some((settings::rounding(tx, company)?, step)))
}

/// The lines of an order and what they come to.
pub(crate) fn document(tx: &mut Tx, order: i64) -> Res<Option<(Vec<Priced>, Document)>> {
    let Some((rounding, step)) = rounding(tx, order)? else {
        return Ok(None);
    };
    let lines = priced(tx, order)?;
    let calc: Vec<Line> = lines.iter().map(|line| line.calc.clone()).collect();
    let document = compute(&calc, rounding, step)?;
    Ok(Some((lines, document)))
}

/// What the order would come to with other quantities, such as those that are invoiced. For lines that are invoiced by
/// their amount it is money instead. Lines that `quantities` doesn't name have none.
pub fn value_of(tx: &mut Tx, order: i64, quantities: &BTreeMap<i64, Dec>) -> Res<Dec> {
    let Some((rounding, step)) = rounding(tx, order)? else {
        return Ok(Dec::ZERO);
    };
    let mut lines = Vec::new();
    for line in priced(tx, order)? {
        let much = quantities.get(&line.id).copied().unwrap_or(Dec::ZERO);
        lines.push(line.part(tx, much, step)?);
    }
    Ok(compute(&lines, rounding, step)?.total)
}

/// What all invoices of an order will come to in the end: its total, without what has come back.
pub fn goal(tx: &mut Tx, order: i64) -> Res<Dec> {
    let mut quantities = BTreeMap::new();
    for id in items(tx, order)? {
        quantities.insert(id, line::got(tx, id)?.whole);
    }
    value_of(tx, order, &quantities)
}

/// The amounts of lines, for as many orders as they belong to.
pub(crate) fn of_lines(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let mut orders = BTreeSet::new();
    let mut wanted = BTreeSet::new();
    for id in ids {
        let order = tx.link(line::MODEL, *id, "order_id")?;
        if let Some(order) = order
            && tx.text(line::MODEL, *id, "kind")? == line::ITEM
        {
            orders.insert(order);
            wanted.insert(*id);
        } else {
            assign(tx, *id, [Dec::ZERO; 3])?;
        }
    }
    for order in orders {
        let Some((lines, document)) = document(tx, order)? else {
            continue;
        };
        for (line, amounts) in lines.iter().zip(&document.lines) {
            if wanted.contains(&line.id) {
                assign(tx, line.id, [amounts.untaxed, amounts.tax, amounts.total])?;
            }
        }
    }
    Ok(())
}

fn assign(tx: &mut Tx, id: i64, amounts: [Dec; 3]) -> Res<()> {
    for (name, amount) in ["untaxed", "tax", "total"].iter().zip(amounts) {
        tx.assign(line::MODEL, id, name, amount)?;
    }
    Ok(())
}

fn totals(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let lines = tx.links(MODEL, *id, "line_ids")?;
        for name in ["untaxed", "tax", "total"] {
            let sum = tx.sum(line::MODEL, &lines, name)?;
            tx.assign(MODEL, *id, name, sum)?;
        }
    }
    Ok(())
}

fn book_untaxed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let lines = tx.links(MODEL, *id, "line_ids")?;
        let sum = tx.sum(line::MODEL, &lines, "book_untaxed")?;
        tx.assign(MODEL, *id, "book_untaxed", sum)?;
    }
    Ok(())
}

fn progress(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = items(tx, *id)?;
        tx.assign(MODEL, *id, "progress_ids", own)?;
    }
    Ok(())
}

fn margins(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let lines = tx.links(MODEL, *id, "line_ids")?;
        let margin = tx.sum(line::MODEL, &lines, "margin")?;
        let book = tx.sum(line::MODEL, &lines, "book_margin")?;
        let untaxed = tx.dec(MODEL, *id, "untaxed")?;
        let percent = if untaxed.is_zero() {
            Dec::ZERO
        } else {
            margin.mul_div(Dec::from(100), untaxed)?.round_digits(1)?
        };
        tx.assign(MODEL, *id, "margin", margin)?;
        tx.assign(MODEL, *id, "book_margin", book)?;
        tx.assign(MODEL, *id, "margin_percent", percent)?;
    }
    Ok(())
}

fn delivery_state(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(MODEL, *id, "state")? != CONFIRMED {
            tx.assign(MODEL, *id, "delivery_state", Value::Null)?;
            tx.assign(MODEL, *id, "has_missing", false)?;
            continue;
        }
        let (mut has_goods, mut has_sent) = (false, false);
        let (mut is_full, mut has_missing) = (true, false);
        for line in items(tx, *id)? {
            let quantity = tx.dec(line::MODEL, line, "quantity")?;
            let delivered = tx.dec(line::MODEL, line, "delivered")?;
            let sent = delivered.add(tx.dec(line::MODEL, line, "returned")?)?;
            if !tx.flag(line::MODEL, line, "is_goods")? || (quantity.is_zero() && sent.is_zero()) {
                continue;
            }
            has_goods = true;
            has_sent |= sent.is_positive();
            is_full &= sent >= quantity;
            has_missing |= tx.dec(line::MODEL, line, "missing")?.is_positive();
        }
        let state = match (has_goods, is_full, has_sent) {
            (false, _, _) => "none",
            (_, true, _) => "full",
            (_, _, true) => "partial",
            _ => "waiting",
        };
        tx.assign(MODEL, *id, "delivery_state", state)?;
        tx.assign(MODEL, *id, "has_missing", has_missing)?;
    }
    Ok(())
}

fn deposit_open(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let deposits = tx.links(MODEL, *id, "deposit_ids")?;
        let open = tx.sum(deposit::MODEL, &deposits, "open")?;
        tx.assign(MODEL, *id, "deposit_open", open)?;
    }
    Ok(())
}

fn invoiced_total(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut sum = Dec::ZERO;
        for item in tx.links(MODEL, *id, "item_ids")? {
            sum = sum.add(billing::signed(tx, item, "total")?)?;
        }
        tx.assign(MODEL, *id, "invoiced_total", sum)?;
    }
    Ok(())
}

fn invoicing(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(MODEL, *id, "state")? != CONFIRMED {
            tx.assign(MODEL, *id, "invoice_state", Value::Null)?;
            tx.assign(MODEL, *id, "to_invoice_total", Dec::ZERO)?;
            continue;
        }
        let (mut now, mut after) = (BTreeMap::new(), BTreeMap::new());
        let (mut is_due, mut is_over, mut is_complete) = (false, false, true);
        let claimed = line::left_to_claims(tx, *id)?;
        let mut has_items = false;
        for line in items(tx, *id)? {
            let line::Got {
                invoiced,
                open: more,
                whole,
            } = line::got(tx, line)?;
            now.insert(line, invoiced);
            if claimed.contains(&line) {
                after.insert(line, invoiced);
                continue;
            }
            is_due |= more.is_positive();
            is_over |= more.is_negative();
            is_complete &= invoiced >= whole;
            has_items |= tx.dec(line::MODEL, line, "quantity")?.is_positive();
            after.insert(line, invoiced.add(more)?);
        }
        let open = tx.dec(MODEL, *id, "deposit_open")?;
        let state = if tx.flag(MODEL, *id, "is_closed")? {
            "closed"
        } else if is_due || open.is_negative() {
            "due"
        } else if is_over || (claimed.is_empty() && is_complete && open.is_positive()) {
            "refund"
        } else if !claimed.is_empty() {
            "claims"
        } else if is_complete && has_items {
            "done"
        } else {
            "waiting"
        };
        let mut amount = Dec::ZERO;
        if matches!(state, "due" | "refund") {
            let value = value_of(tx, *id, &after)?;
            let less = billing::deduction(value, open, goal(tx, *id)?)?;
            amount = value.sub(value_of(tx, *id, &now)?)?.sub(less)?;
        }
        tx.assign(MODEL, *id, "invoice_state", state)?;
        tx.assign(MODEL, *id, "to_invoice_total", amount)?;
    }
    Ok(())
}
