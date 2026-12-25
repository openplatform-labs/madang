//! The moving average cost of a product in stock.

use crate::exact::Exact;
use mbase::{Dec, Error, Res, Round};

/// Without a quantity there is no value. A shortage has a negative value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stock {
    pub quantity: Dec,
    /// In the company's currency, rounded to its step.
    pub value: Dec,
    /// For one unit, to 6 decimals. It stays when the stock runs out, for what may still go out.
    pub cost: Dec,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Received {
    pub stock: Stock,
    /// `old value + received value - new value`. Not zero only after a shortage, whose goods turned out to cost more
    /// (or less, if negative) than was assumed when they went out.
    pub correction: Dec,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Issued {
    pub stock: Stock,
    /// `old value - new value`.
    pub value: Dec,
}

/// Goods that cost `value` in all come in.
pub fn receive(stock: &Stock, quantity: Dec, value: Dec, step: Dec) -> Res<Received> {
    check_quantity(quantity)?;
    let new_quantity = stock.quantity.add(quantity)?;
    let sum = stock.value.add(value)?;
    if stock.quantity.is_positive() {
        let cost = Exact::from(sum).div(&Exact::from(new_quantity))?;
        return Ok(Received {
            stock: Stock {
                quantity: new_quantity,
                value: sum,
                cost: cost.dec()?,
            },
            correction: Dec::ZERO,
        });
    }
    let cost = Exact::from(value).div(&Exact::from(quantity))?;
    let new_value = Exact::from(new_quantity)
        .mul(&cost)
        .round(step, Round::HalfUp)?;
    Ok(Received {
        stock: Stock {
            quantity: new_quantity,
            value: new_value,
            cost: cost.dec()?,
        },
        correction: sum.sub(new_value)?,
    })
}

/// Goods go out at the average cost. The last ones take the whole value that is left with them.
pub fn issue(stock: &Stock, quantity: Dec, step: Dec) -> Res<Issued> {
    check_quantity(quantity)?;
    let new_quantity = stock.quantity.sub(quantity)?;
    let value = if new_quantity.is_positive() {
        let of_all = Exact::from(quantity).div(&Exact::from(stock.quantity))?;
        let share = Exact::from(stock.value).mul(&of_all);
        share.round(step, Round::HalfUp)?
    } else {
        let owed = Exact::from(new_quantity).mul(&Exact::from(stock.cost));
        stock.value.sub(owed.round(step, Round::HalfUp)?)?
    };
    Ok(Issued {
        stock: Stock {
            quantity: new_quantity,
            value: stock.value.sub(value)?,
            cost: stock.cost,
        },
        value,
    })
}

fn check_quantity(quantity: Dec) -> Res<()> {
    if quantity.is_positive() {
        Ok(())
    } else {
        Err(Error::Invalid("수량은 0보다 커야 합니다.".to_string()))
    }
}
