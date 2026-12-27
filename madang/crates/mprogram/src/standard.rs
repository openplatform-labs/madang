//! The modules that come with Madang, and the invented company that shows them.

use mbase::Res;
use mkernel::{Builder, Tx};
use mui::Module;

/// Each module after those that it builds on. It is the order in which they are declared, make their first records, and
/// stand on the rail. A module from elsewhere goes behind them.
pub const MODULES: &[Module] = &[
    app_base::MODULE,
    app_hr::MODULE,
    app_crm::MODULE,
    app_stock::MODULE,
    app_account::MODULE,
    app_sale::MODULE,
    app_purchase::MODULE,
    app_valuation::MODULE,
];

/// How a module from a file names the ones that it needs, and a field that is there only with that module.
const MARKS: &[(&str, &str, &str)] = &[
    ("app_base", "res.company", "name"),
    ("app_hr", "hr.employee", "name"),
    ("app_crm", "crm.lead", "name"),
    ("app_stock", "stock.transfer", "name"),
    ("app_account", "account.move", "name"),
    ("app_sale", "sale.order", "name"),
    ("app_purchase", "purchase.order", "name"),
    ("app_valuation", "product.category", "stock_worth"),
];

/// Those of `MODULES` that are among these. A program may leave some of them out.
pub fn names_of(modules: &[Module]) -> Res<Vec<&'static str>> {
    let registry = mui::declare_models(modules, |_: &mut Builder| Ok(()))?;
    let there = MARKS
        .iter()
        .filter(|(_, model, field)| registry.field(model, field).is_ok());
    Ok(there.map(|(name, _, _)| *name).collect())
}

/// The invented company, in the same order. Only its people come last, since each demo makes accounts of its own.
pub fn load_demo(tx: &mut Tx) -> Res<()> {
    app_base::demo::load(tx)?;
    app_crm::demo::load(tx)?;
    app_stock::demo::load(tx)?;
    app_account::demo::load(tx)?;
    app_sale::demo::load(tx)?;
    app_purchase::demo::load(tx)?;
    app_valuation::demo::load(tx)?;
    app_hr::demo::load(tx)
}
