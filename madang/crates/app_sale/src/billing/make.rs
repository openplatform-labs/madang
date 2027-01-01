//! Makes the invoices and refunds of orders.

use super::share::{self, Row, Share};
use crate::{line, must, order, refuse};
use app_account::entry::Kind;
use app_account::invoice;
use mbase::{Dec, Error, Res, Round};
use mcalc::tax::{Document, Line, compute};
use mkernel::*;
use std::collections::{BTreeMap, BTreeSet};

/// How much of the down payments an invoice takes off. It is never less than the rest of the order needs, and nothing of
/// them is left in the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deposits {
    /// When they have to be.
    AtLast,
    /// As far as this invoice goes.
    AtOnce,
    /// The same part of them as is invoiced of the order, this invoice counted in.
    InStep,
}

/// What is to be invoiced of one order now.
#[derive(Debug, Clone)]
pub struct Bill {
    pub order: i64,
    /// Lines with quantities in their own unit, or with money before taxes if they are invoiced by their amount. Less
    /// than nothing is refunded.
    pub wants: Vec<(i64, Dec)>,
    pub deposits: Deposits,
    /// It comes from a claim, which alone may ask for lines that are claimed.
    pub is_claim: bool,
}

/// All that can be invoiced of an order by the rules of its lines, and what has to be refunded. What is claimed is not
/// among it.
pub fn due(tx: &mut Tx, order: i64) -> Res<Bill> {
    let mut wants = Vec::new();
    let claimed = line::left_to_claims(tx, order)?;
    for id in order::items(tx, order)? {
        let open = line::got(tx, id)?.open;
        if !open.is_zero() && !claimed.contains(&id) {
            wants.push((id, open));
        }
    }
    Ok(Bill {
        order,
        wants,
        deposits: Deposits::AtLast,
        is_claim: false,
    })
}

/// What `create` would make of a bill, without making it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Preview {
    /// Before taxes, the down payments taken off.
    pub untaxed: Dec,
    pub tax: Dec,
    pub total: Dec,
    /// What is taken off for down payments, before taxes.
    pub deducted: Dec,
}

/// Says what an invoice for this would come to. Refuses what `create` refuses. Runs without the rights of the user.
pub fn preview(tx: &mut Tx, bill: &Bill) -> Res<Preview> {
    tx.sudo(|tx| {
        check(tx, bill)?;
        let mut shares = [share::of(tx, bill)?];
        correct(tx, bill.order, &mut shares)?;
        let Some((rounding, step)) = order::rounding(tx, bill.order)? else {
            return Err(refuse("주문의 '통화'를 정해 주십시오."));
        };
        let (mut lines, mut is_deposit) = (Vec::new(), Vec::new());
        for row in shares.into_iter().flat_map(|share| share.rows) {
            if let Some(calc) = row.calc {
                lines.push(calc);
                is_deposit.push(row.vals.has("sale_deposit_id"));
            }
        }
        let document = compute(&lines, rounding, step)?;
        let mut found = Preview::default();
        for (amounts, is_deposit) in document.lines.iter().zip(is_deposit) {
            found.untaxed = found.untaxed.add(amounts.untaxed)?;
            if is_deposit {
                found.deducted = found.deducted.sub(amounts.untaxed)?;
            }
        }
        found.total = document.total;
        found.tax = found.total.sub(found.untaxed)?;
        Ok(found)
    })
}

/// Drafts for what the bills say. Orders of one customer with the same address, currency, payment term and salesperson
/// share an invoice. What comes to less than nothing becomes a refund. Runs without the rights of the user, who must be
/// allowed to change the orders.
pub fn create(tx: &mut Tx, bills: &[Bill]) -> Res<Vec<i64>> {
    crate::work(tx, |tx| {
        let mut groups: BTreeMap<Vec<Option<i64>>, Vec<Share>> = BTreeMap::new();
        let mut seen = BTreeSet::new();
        for bill in bills {
            if !seen.insert(bill.order) {
                return Err(Error::Bug("an order has two bills at once".to_string()));
            }
            check(tx, bill)?;
            let share = share::of(tx, bill)?;
            if share.rows.is_empty() {
                let name = tx.text(order::MODEL, bill.order, "name")?;
                return Err(Error::Invalid(format!(
                    "{name}에는 지금 청구할 것이 없습니다."
                )));
            }
            let mut key = Vec::new();
            for name in [
                "company_id",
                "invoice_partner_id",
                "currency_id",
                "term_id",
                "user_id",
            ] {
                key.push(tx.link(order::MODEL, bill.order, name)?);
            }
            groups.entry(key).or_default().push(share);
        }
        let mut made = Vec::new();
        for shares in groups.into_values() {
            made.push(write(tx, shares)?);
        }
        Ok(made)
    })
}

fn check(tx: &mut Tx, bill: &Bill) -> Res<()> {
    let name = tx.text(order::MODEL, bill.order, "name")?;
    if tx.text(order::MODEL, bill.order, "state")? != order::CONFIRMED {
        return Err(Error::Invalid(format!(
            "{name}은(는) 확정한 주문이 아니라 청구할 수 없습니다."
        )));
    }
    if tx.flag(order::MODEL, bill.order, "is_closed")? {
        return Err(Error::Invalid(format!(
            "{name}은(는) 청구를 마감했습니다. 마감을 먼저 푸십시오."
        )));
    }
    let claimed = if bill.is_claim {
        BTreeSet::new()
    } else {
        line::left_to_claims(tx, bill.order)?
    };
    for (id, quantity) in &bill.wants {
        if tx.link(line::MODEL, *id, "order_id")? != Some(bill.order) {
            return Err(refuse("다른 주문의 품목입니다."));
        }
        let open = line::got(tx, *id)?.open;
        if claimed.contains(id) {
            return Err(Error::Invalid(format!(
                "'{}'은(는) 기성으로 청구하는 품목입니다. 주문이 아니라 '기성 청구'에서 청구하십시오.",
                share::title(tx, *id)?
            )));
        }
        if line::is_by_amount(tx, *id)? {
            let step = order::rounding(tx, bill.order)?.map_or(Dec::ONE, |(_, step)| step);
            if quantity.round_step(step, Round::HalfUp)? != *quantity {
                return Err(Error::Invalid(format!(
                    "'{}'의 금액은 {} 단위로 적어 주십시오.",
                    share::title(tx, *id)?,
                    step.shown()
                )));
            }
        }
        let (least, most) = (open.min(Dec::ZERO), open.max(Dec::ZERO));
        if *quantity < least || *quantity > most {
            return Err(Error::Invalid(format!(
                "'{}'은(는) 지금 {}까지 청구할 수 있습니다.",
                share::title(tx, *id)?,
                open.shown()
            )));
        }
    }
    Ok(())
}

/// One document for all the shares, which belong to orders with the same terms.
pub(super) fn write(tx: &mut Tx, mut shares: Vec<Share>) -> Res<i64> {
    let Some(first) = shares.first().map(|share| share.order) else {
        return Err(Error::Bug("an invoice without orders".to_string()));
    };
    let total = correct(tx, first, &mut shares)?;
    let is_refund = total.is_negative();
    let is_one = shares.len() == 1;

    let mut items = Vec::new();
    let mut names = Vec::new();
    for share in shares {
        let name = tx.text(order::MODEL, share.order, "name")?;
        if !is_one {
            items.push(vals! {
                "kind" => "section",
                "name" => format!("주문 {name}"),
                "sale_order_id" => share.order,
            });
        }
        names.push(name);
        for row in share.rows {
            items.push(item(row, is_refund)?);
        }
    }
    let company = tx.link(order::MODEL, first, "company_id")?;
    let mut vals = vals! {
        "partner_id" => must(tx.link(order::MODEL, first, "invoice_partner_id")?, "청구지")?,
        "company_id" => company,
        "currency_id" => tx.link(order::MODEL, first, "currency_id")?,
        "term_id" => if is_refund { None } else { tx.link(order::MODEL, first, "term_id")? },
        "origin" => names.join(", "),
    };
    if is_one {
        vals.put("ref", tx.text(order::MODEL, first, "customer_ref")?);
    }
    let kind = if is_refund {
        Kind::SaleRefund
    } else {
        Kind::SaleInvoice
    };
    tx.in_company(company, |tx| invoice::create(tx, kind, vals, items))
}

/// On a refund everything stands the other way round.
fn item(row: Row, is_refund: bool) -> Res<Vals> {
    let mut vals = row.vals;
    let Some(calc) = row.calc else {
        return Ok(vals);
    };
    let mut quantity = calc.quantity;
    if is_refund {
        quantity = quantity.neg()?;
        if vals.has("sale_deposit_amount") {
            let effect = vals.dec("sale_deposit_amount")?;
            vals.put("sale_deposit_amount", effect.neg()?);
        }
    }
    vals.put("quantity", quantity);
    vals.put("unit_price", calc.unit_price);
    vals.put("discount", calc.discount);
    Ok(vals)
}

/// Adds to each share what it lacks, and says what all of them come to. An amount without taxes changes nothing about
/// the other rows if the taxes are rounded once, but who bears an odd step may change, so it is looked at again.
fn correct(tx: &mut Tx, first: i64, shares: &mut [Share]) -> Res<Dec> {
    let Some((rounding, step)) = order::rounding(tx, first)? else {
        return Err(refuse("주문의 '통화'를 정해 주십시오."));
    };
    let mut corrections = vec![Dec::ZERO; shares.len()];
    for _ in 0..5 {
        let mut lines = Vec::new();
        let mut counts = Vec::new();
        for (share, correction) in shares.iter().zip(&corrections) {
            let before = lines.len();
            lines.extend(share.rows.iter().filter_map(|row| row.calc.clone()));
            if !correction.is_zero() {
                lines.push(plain(*correction));
            }
            counts.push(lines.len().saturating_sub(before));
        }
        let document = compute(&lines, rounding, step)?;
        let sums = by_share(&document, &counts)?;
        let mut is_right = true;
        for ((share, sum), correction) in shares.iter().zip(sums).zip(&mut corrections) {
            let gap = share.target.sub(sum)?;
            let next = correction.add(gap)?;
            if !gap.is_zero() && next.abs()? <= share.slack {
                *correction = next;
                is_right = false;
            }
        }
        if is_right {
            for (share, correction) in shares.iter_mut().zip(&corrections) {
                if !correction.is_zero() {
                    share.rows.push(Row {
                        vals: vals! {
                            "kind" => "item",
                            "name" => "끝수 조정",
                            "sale_order_id" => share.order,
                            "tax_ids" => Vec::<i64>::new(),
                        },
                        calc: Some(plain(*correction)),
                    });
                }
            }
            return Ok(document.total);
        }
    }
    Err(refuse(
        "송장의 끝수를 맞추지 못했습니다. 주문을 하나씩 청구해 보십시오.",
    ))
}

fn plain(amount: Dec) -> Line {
    Line {
        unit_price: amount,
        quantity: Dec::ONE,
        discount: Dec::ZERO,
        taxes: Vec::new(),
    }
}

fn by_share(document: &Document, counts: &[usize]) -> Res<Vec<Dec>> {
    let mut sums = Vec::new();
    let mut rest = document.lines.iter();
    for count in counts {
        let mut sum = Dec::ZERO;
        for _ in 0..*count {
            if let Some(amounts) = rest.next() {
                sum = sum.add(amounts.total)?;
            }
        }
        sums.push(sum);
    }
    Ok(sums)
}
