//! What all people of the random seasons share: what they choose from, and how.

use crate::chance::Chance;
use crate::firm::*;
use app_base::demo;
use mbase::{Date, Dec, Res};
use mkernel::*;

pub struct Hands {
    pub chance: Chance,
    pub customers: Vec<i64>,
    pub vendors: Vec<i64>,
    /// Those of the list of goods and services that are sold and bought here.
    pub products: Vec<i64>,
    pub currencies: Vec<i64>,
    /// Whether somebody changes invoices of orders by hand and notes rates for days that have passed. Then orders keep
    /// what was computed before, and only the books have to agree.
    pub is_rough: bool,
    next_lot: usize,
}

impl Hands {
    pub fn new(tx: &mut Tx, seed: u64, is_rough: bool) -> Res<Hands> {
        let mut customers = Vec::new();
        for code in ["DC01", "DC02", "DC05", "DC10", "DC11"] {
            customers.push(demo::partner(tx, code)?);
        }
        let mut vendors = Vec::new();
        for code in ["DV01", "DV02", "DV04", "DV05", "DV06"] {
            vendors.push(demo::partner(tx, code)?);
        }
        let mut products = Vec::new();
        for code in [
            "PAP-A4-80",
            "PEN-HB",
            "PCK-KP",
            "PCK-LBL",
            "DEV-LM",
            "PCK-TP-C",
            "PAP-DIARY",
            "SVC-PRT",
            "SVC-DLV",
        ] {
            products.push(demo::product(tx, code)?);
        }
        let mut currencies = Vec::new();
        for code in ["KRW", "USD", "JPY", "CNY"] {
            currencies.push(tx.xid(&format!("base.currency/{code}"))?);
        }
        Ok(Hands {
            chance: Chance::new(seed),
            customers,
            vendors,
            products,
            currencies,
            is_rough,
            next_lot: 0,
        })
    }

    /// One of those that this user may see. The latest are chosen more often, so that stories go on.
    pub fn any(&mut self, tx: &mut Tx, model: &str, domain: Domain) -> Res<Option<i64>> {
        let mut found = tx.search(model, domain)?;
        found.sort_unstable();
        if self.chance.once_in(2) {
            let old = found.len().saturating_sub(6);
            return Ok(self.chance.pick(&found[old..]));
        }
        Ok(self.chance.pick(&found))
    }

    pub fn number(&mut self, end: usize) -> Dec {
        Dec::from_int(i64::try_from(self.chance.below(end)).unwrap()).unwrap()
    }

    /// Whole pieces, or with grams for what is weighed.
    pub fn quantity(&mut self, tx: &mut Tx, product: i64) -> Res<Dec> {
        let whole = self.number(9).add(Dec::ONE)?;
        let step = tx.sudo(|tx| tx.dec("product.product", product, "unit_id.step"))?;
        if step == Dec::ONE {
            return Ok(whole);
        }
        whole.add(self.number(1000).mul(step)?)
    }

    /// Up to about ninety thousand, some with a fraction.
    pub fn price(&mut self) -> Res<Dec> {
        match self.chance.below(4) {
            0 => self.number(9000).mul(dec("0.37")),
            1 => self.number(900_000).mul(dec("0.1")),
            _ => self.number(90).add(Dec::ONE)?.mul(Dec::from(1000)),
        }
    }

    /// Today or some time before.
    pub fn day(&mut self, tx: &Tx, most: usize) -> Res<Date> {
        if self.chance.once_in(2) {
            return Ok(tx.today());
        }
        let days = i32::try_from(self.chance.below(most)).unwrap_or(0);
        tx.today().add_days(days.saturating_neg())
    }

    /// New numbers for what comes in: one for all of it, or one for each piece.
    pub fn lots(&mut self, tracking: &str, quantity: Dec) -> Res<String> {
        let mut names = Vec::new();
        match tracking {
            "serial" => {
                let mut left = quantity;
                while left.is_positive() {
                    self.next_lot = self.next_lot.saturating_add(1);
                    names.push(format!("SN{}", self.next_lot));
                    left = left.sub(Dec::ONE)?;
                }
            }
            "lot" if quantity.is_positive() => {
                self.next_lot = self.next_lot.saturating_add(1);
                names.push(format!("L{}", self.next_lot));
            }
            _ => {}
        }
        Ok(names.join(", "))
    }
}

/// What somebody does. It says whether there was anything to do.
pub type Work = fn(&mut Hands, &mut Tx) -> Res<bool>;

/// Runs the action on one of the records, if there is any.
pub fn on_one(
    hands: &mut Hands,
    tx: &mut Tx,
    model: &str,
    domain: Domain,
    action: &str,
    args: &Vals,
) -> Res<bool> {
    let Some(id) = hands.any(tx, model, domain)? else {
        return Ok(false);
    };
    tx.run_action(model, action, &[id], args)?;
    Ok(true)
}
