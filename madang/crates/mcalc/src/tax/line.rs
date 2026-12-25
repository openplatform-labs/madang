use super::{Line, Tax, TaxAmount};
use crate::exact::Exact;
use mbase::{Dec, Error, Res, Round};

/// What a line comes to before its document is rounded.
pub(super) struct RawLine<'a> {
    pub untaxed: Exact,
    pub taxes: Vec<(&'a Tax, Exact)>,
}

/// Evaluates a line's taxes, given in their order. With a `step`, the price and each amount are rounded. The taxes on
/// top are based on rounded amounts, while those in the price all come from its exact solution.
pub(super) fn evaluate<'a>(line: &Line, taxes: &[&'a Tax], step: Option<Dec>) -> Res<RawLine<'a>> {
    let price = settle(line.price(), step)?;
    let mut untaxed = price.clone();
    let mut held: Vec<Option<Exact>> = taxes.iter().map(|_| None).collect();
    if taxes.iter().any(|tax| tax.price_included) {
        let exact = untaxed_in(&price, line, taxes)?;
        let amounts = amounts_on(&exact, line, taxes, &held, None)?;
        for ((slot, tax), amount) in held.iter_mut().zip(taxes.iter()).zip(amounts) {
            if tax.price_included {
                let amount = settle(amount, step)?;
                untaxed = untaxed.sub(&amount);
                *slot = Some(amount);
            }
        }
    }
    let amounts = amounts_on(&untaxed, line, taxes, &held, step)?;
    Ok(RawLine {
        untaxed,
        taxes: taxes.iter().copied().zip(amounts).collect(),
    })
}

/// Whether the later tax is also charged on the earlier one.
pub(super) fn counts_in(earlier: &Tax, later: &Tax) -> bool {
    earlier.affects_next && later.affected
}

/// The untaxed amount that makes `price` once the taxes that the price holds are added. Their sum grows evenly with the
/// untaxed amount, so its values for 0 and 1 give all others.
fn untaxed_in(price: &Exact, line: &Line, taxes: &[&Tax]) -> Res<Exact> {
    let none: Vec<Option<Exact>> = taxes.iter().map(|_| None).collect();
    let held_on = |untaxed: Exact| -> Res<Exact> {
        let amounts = amounts_on(&untaxed, line, taxes, &none, None)?;
        let pairs = taxes.iter().zip(amounts.iter());
        let included = pairs.filter(|(tax, _)| tax.price_included);
        Ok(included.fold(Exact::zero(), |sum, (_, amount)| sum.add(amount)))
    };
    let at_zero = held_on(Exact::zero())?;
    let growth = held_on(Exact::one())?.sub(&at_zero);
    price
        .sub(&at_zero)
        .div(&divisor(Exact::one().add(&growth))?)
}

/// The amount of each tax, unless it is `known` already.
fn amounts_on(
    untaxed: &Exact,
    line: &Line,
    taxes: &[&Tax],
    known: &[Option<Exact>],
    step: Option<Dec>,
) -> Res<Vec<Exact>> {
    let mut amounts: Vec<Exact> = Vec::new();
    for (index, (tax, known)) in taxes.iter().zip(known.iter()).enumerate() {
        if let Some(amount) = known {
            amounts.push(amount.clone());
            continue;
        }
        let mut base = untaxed.clone();
        for (earlier, amount) in taxes.iter().zip(amounts.iter()) {
            if counts_in(earlier, tax) {
                base = base.add(amount);
            }
        }
        let amount = match tax.amount {
            TaxAmount::Percent(rate) => base.mul(&Exact::percent(rate)),
            TaxAmount::Division(rate) => {
                let net = Exact::one().sub(&rates_beside(taxes, index));
                base.mul(&Exact::percent(rate)).div(&divisor(net)?)?
            }
            TaxAmount::Fixed(each) => fixed_amount(line, each),
            TaxAmount::Group(_) => Exact::zero(),
        };
        amounts.push(settle(amount, step)?);
    }
    Ok(amounts)
}

/// The rates of the division taxes that share one gross amount with this one, and its own.
fn rates_beside(taxes: &[&Tax], index: usize) -> Exact {
    let mut rates = Exact::zero();
    let mut previous: Option<&Tax> = None;
    for (place, tax) in taxes.iter().enumerate() {
        if !previous.is_some_and(|previous| side_by_side(previous, tax)) {
            if place > index {
                break;
            }
            rates = Exact::zero();
        }
        if let TaxAmount::Division(rate) = tax.amount {
            rates = rates.add(&Exact::percent(rate));
        }
        previous = Some(tax);
    }
    rates
}

fn side_by_side(earlier: &Tax, later: &Tax) -> bool {
    matches!(earlier.amount, TaxAmount::Division(_))
        && matches!(later.amount, TaxAmount::Division(_))
        && earlier.price_included == later.price_included
        && earlier.affects_next == later.affects_next
        && !counts_in(earlier, later)
}

fn fixed_amount(line: &Line, each: Dec) -> Exact {
    let amount = Exact::from(each).mul(&Exact::from(line.quantity));
    if line.unit_price.is_negative() {
        amount.neg()
    } else {
        amount
    }
}

fn divisor(value: Exact) -> Res<Exact> {
    if value.is_zero() {
        return Err(Error::Invalid(
            "세율의 합이 -100%인 포함 세금이나 100%인 나눗셈 세금은 계산할 수 없습니다."
                .to_string(),
        ));
    }
    Ok(value)
}

fn settle(amount: Exact, step: Option<Dec>) -> Res<Exact> {
    match step {
        Some(step) => amount.round(step, Round::HalfUp).map(Exact::from),
        None => Ok(amount),
    }
}
