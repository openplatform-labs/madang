use super::{MODEL, exchange};
use crate::account::{PAYABLE, RECEIVABLE};
use crate::entry::{self, Kind, LINE};
use crate::{refuse, settings};
use mbase::{Date, Dec, Error, Res};
use mcalc::money;
use mcalc::payment::{Open, pair_up};
use mkernel::*;
use std::collections::BTreeMap;

/// One side of a match, as far as it is open. The amounts are above zero for both sides.
struct Side {
    line: i64,
    account: i64,
    partner: Option<i64>,
    company: i64,
    currency: i64,
    date: Date,
    own: Dec,
    foreign: Dec,
    is_debit: bool,
}

impl Side {
    fn read(tx: &mut Tx, line: i64) -> Res<Side> {
        if tx.text(LINE, line, "state")? != "posted" {
            return Err(refuse("전기된 전표만 맞출 수 있습니다."));
        }
        let missing = || refuse("맞출 수 없는 전표 줄입니다.");
        let account = tx.link(LINE, line, "account_id")?.ok_or_else(missing)?;
        if !tx.flag(LINE, line, "account_id.can_match")? {
            let label = tx.text(LINE, line, "account_id.label")?;
            return Err(Error::Invalid(format!(
                "계정과목 '{label}'은(는) 맞춤을 쓰지 않습니다."
            )));
        }
        let own = tx.dec(LINE, line, "residual")?;
        let foreign = tx.dec(LINE, line, "residual_currency")?;
        let kind = tx.text(LINE, line, "account_type")?;
        let owes = kind == RECEIVABLE || kind == PAYABLE;
        Ok(Side {
            line,
            account,
            partner: match owes {
                true => tx.link(LINE, line, "partner_id")?,
                false => None,
            },
            company: tx.link(LINE, line, "company_id")?.ok_or_else(missing)?,
            currency: tx.link(LINE, line, "currency_id")?.ok_or_else(missing)?,
            date: tx.date(LINE, line, "date")?.ok_or_else(missing)?,
            own: own.abs()?,
            foreign: foreign.abs()?,
            is_debit: own.is_positive() || (own.is_zero() && foreign.is_positive()),
        })
    }

    fn is_open(&self) -> bool {
        !self.own.is_zero() || !self.foreign.is_zero()
    }

    /// What this much of the open amount is worth in the books.
    fn share(&self, foreign: Dec, step: Dec) -> Res<Dec> {
        if foreign == self.foreign {
            return Ok(self.own);
        }
        let share = self.own.mul_div(foreign, self.foreign)?;
        Ok(money::round(share, step)?.min(self.own))
    }
}

/// Settles a debit with a credit, `limit` at most, which is in the currency of the lines. Returns the match, or `None`
/// if nothing was open. Both have to be posted, on the same account, of the same partner and in the same currency. If the
/// rate has changed in between, an entry for the difference is posted at once.
pub fn pair(tx: &mut Tx, debit: i64, credit: i64, limit: Option<Dec>) -> Res<Option<i64>> {
    tx.sudo(|tx| {
        let debit = Side::read(tx, debit)?;
        let credit = Side::read(tx, credit)?;
        if !debit.is_open() || !credit.is_open() {
            return Ok(None);
        }
        check(&debit, &credit)?;
        let company = debit.company;
        tx.in_company(Some(company), |tx| pair_sides(tx, &debit, &credit, limit))
    })
}

fn check(debit: &Side, credit: &Side) -> Res<()> {
    if !debit.is_debit || credit.is_debit {
        return Err(refuse("차변 하나와 대변 하나를 맞추어 주십시오."));
    }
    if debit.company != credit.company {
        return Err(refuse("다른 회사의 전표와는 맞출 수 없습니다."));
    }
    if debit.account != credit.account {
        return Err(refuse("계정과목이 같은 줄끼리만 맞출 수 있습니다."));
    }
    if debit.partner != credit.partner {
        return Err(refuse("거래처가 같은 줄끼리만 맞출 수 있습니다."));
    }
    if debit.currency != credit.currency {
        return Err(refuse(
            "통화가 같은 줄끼리만 맞출 수 있습니다. 송장의 통화로 수금이나 지급을 적어 주십시오.",
        ));
    }
    Ok(())
}

fn pair_sides(tx: &mut Tx, debit: &Side, credit: &Side, limit: Option<Dec>) -> Res<Option<i64>> {
    let books = app_base::currency::of_company(tx)?;
    let step = app_base::currency::step(tx, books)?;
    let mut foreign = debit.foreign.min(credit.foreign);
    if let Some(limit) = limit {
        if !limit.is_positive() {
            return Err(refuse("맞출 금액은 0보다 커야 합니다."));
        }
        foreign = foreign.min(limit);
    }
    let (from_debit, from_credit) = if foreign.is_zero() {
        // Only a difference in the books is left on one of them.
        let own = debit.own.min(credit.own);
        (own, own)
    } else {
        (debit.share(foreign, step)?, credit.share(foreign, step)?)
    };
    let own = from_debit.min(from_credit);
    if own.is_zero() && foreign.is_zero() {
        return Ok(None);
    }
    let date = settings::open_day(tx, debit.company, debit.date.max(credit.date))?;
    let vals = vals! { "date" => date, "is_exchange" => false };
    let matched = record(tx, vals, debit, credit, own, foreign)?;
    let gap = from_debit.sub(from_credit)?;
    if !gap.is_zero() {
        let side = if gap.is_positive() { debit } else { credit };
        let rest = gap.abs()?;
        let is_back = takes_back(tx, debit.line)? || takes_back(tx, credit.line)?;
        let entry = exchange::settle_rest(tx, side.line, rest, side.is_debit, date, is_back)?;
        let other = Side::read(tx, entry.line)?;
        let (debit, credit) = if side.is_debit {
            (side, &other)
        } else {
            (&other, side)
        };
        let vals = vals! { "date" => date, "is_exchange" => true };
        record(tx, vals, debit, credit, rest, Dec::ZERO)?;
        tx.set(MODEL, matched, "exchange_move_id", entry.id)?;
    }
    Ok(Some(matched))
}

/// Whether the entry of this line is a refund or reverses another one.
fn takes_back(tx: &mut Tx, line: i64) -> Res<bool> {
    let kind = Kind::from_code(&tx.text(LINE, line, "move_kind")?);
    let is_refund = kind.is_some_and(|kind| kind.is_refund());
    Ok(is_refund || tx.link(LINE, line, "move_id.reversed_id")?.is_some())
}

fn record(
    tx: &mut Tx,
    vals: Vals,
    debit: &Side,
    credit: &Side,
    own: Dec,
    foreign: Dec,
) -> Res<i64> {
    let vals = vals
        .set("debit_line_id", debit.line)
        .set("credit_line_id", credit.line)
        .set("amount", own)
        .set("amount_currency", foreign);
    tx.create(MODEL, vals)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Fitting {
    account: i64,
    partner: Option<i64>,
    currency: i64,
    /// Whether only a difference in the books is left, and nothing in the currency.
    is_rest: bool,
}

/// Matches whatever fits together among these lines: the same account, partner and currency, what is due first before
/// the rest. Lines that aren't open are left out. Returns the matches.
pub fn settle(tx: &mut Tx, lines: &[i64]) -> Res<Vec<i64>> {
    tx.sudo(|tx| {
        let mut groups: BTreeMap<Fitting, (Vec<Open>, Vec<Open>)> = BTreeMap::new();
        for line in lines {
            if !tx.flag(LINE, *line, "is_open")? {
                continue;
            }
            let side = Side::read(tx, *line)?;
            let is_rest = side.foreign.is_zero();
            let amount = if is_rest { side.own } else { side.foreign };
            let due = match entry::held::day(tx, *line)? {
                Some(due) => due,
                // What is held back is paid last.
                None if tx.text(LINE, *line, "kind")? == "due" => Date::from_ymd(9999, 12, 31)?,
                None => side.date,
            };
            let open = Open {
                id: *line,
                due,
                amount,
            };
            let fitting = Fitting {
                account: side.account,
                partner: side.partner,
                currency: side.currency,
                is_rest,
            };
            let group = groups.entry(fitting).or_default();
            if side.is_debit {
                group.0.push(open);
            } else {
                group.1.push(open);
            }
        }
        let mut made = Vec::new();
        for (fitting, (debits, credits)) in &groups {
            for matched in pair_up(debits, credits)? {
                let amount = (!fitting.is_rest).then_some(matched.amount);
                made.extend(pair(tx, matched.debit, matched.credit, amount)?);
            }
        }
        Ok(made)
    })
}

/// Opens both sides again. The entry for a difference in rates is taken back by another one. What was settled in a closed
/// period stays, because its lists of open amounts have been handed on.
pub fn undo(tx: &mut Tx, matches: &[i64]) -> Res<()> {
    tx.sudo(|tx| {
        for id in matches {
            check_day(tx, *id)?;
            for side in ["debit_move_id", "credit_move_id"] {
                if let Some(entry) = tx.link(MODEL, *id, side)? {
                    entry::check_payment_kept(tx, entry)?;
                }
            }
        }
        release(tx, matches)
    })
}

fn check_day(tx: &mut Tx, id: i64) -> Res<()> {
    let company = tx.link(MODEL, id, "company_id")?;
    let date = tx.date(MODEL, id, "date")?;
    let (Some(company), Some(date)) = (company, date) else {
        return Ok(());
    };
    match settings::earliest(tx, company)? {
        Some(first) if date < first => Err(Error::Invalid(format!(
            "{}에 맞춘 내역은 마감된 기간에 있어 풀 수 없습니다. 오늘 날짜로 환불을 만들거나 수금·지급을 적어 바로잡아 주십시오.",
            date.korean()
        ))),
        _ => Ok(()),
    }
}

/// The same on any day, for a payment that is taken back as a whole.
pub(crate) fn release(tx: &mut Tx, matches: &[i64]) -> Res<()> {
    tx.sudo(|tx| {
        for id in matches {
            if tx.flag(MODEL, *id, "is_exchange")? {
                return Err(refuse(
                    "환차 정리는 따로 풀 수 없습니다. 원래의 맞춤을 풀어 주십시오.",
                ));
            }
            let company = tx.link(MODEL, *id, "company_id")?;
            let exchange = tx.link(MODEL, *id, "exchange_move_id")?;
            tx.delete(MODEL, &[*id])?;
            if let Some(exchange) = exchange {
                tx.in_company(company, |tx| exchange::take_back(tx, exchange))?;
            }
        }
        Ok(())
    })
}
