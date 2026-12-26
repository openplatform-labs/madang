//! The modules that come with Madang, and the invented company that shows them.

use mbase::Res;
use mkernel::Tx;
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
