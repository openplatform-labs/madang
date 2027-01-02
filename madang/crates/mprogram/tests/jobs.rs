//! A company without projects has the same books, whether the module for them is there or not.

use app_account::entry::LINE;
use mbase::{Clock, DateTime, Res};
use mkernel::*;
use mprogram::standard;
use mui::Module;

/// The modules of the program, but for `app_job` and `app_segment`, which stands on it.
const WITHOUT: &[Module] = &[
    app_base::MODULE,
    app_hr::MODULE,
    app_crm::MODULE,
    app_stock::MODULE,
    app_account::MODULE,
    app_sale::MODULE,
    app_commerce::MODULE,
    app_purchase::MODULE,
    app_valuation::MODULE,
    mpackage::manage::MODULE,
];

/// Every line of the ledger of the invented company.
fn books(modules: &[Module]) -> Res<Vec<String>> {
    let registry = mui::declare_models(modules, |_: &mut Builder| Ok(()))?;
    let clock = Clock::fixed(DateTime::from_secs(1_798_070_400)?);
    let mut db = Db::for_tests(registry, clock)?;
    db.run(&Ctx::system(), |tx| {
        if modules.len() == standard::MODULES.len() {
            return standard::load_demo(tx);
        }
        app_base::demo::load(tx)?;
        app_crm::demo::load(tx)?;
        app_stock::demo::load(tx)?;
        app_account::demo::load(tx)?;
        app_sale::demo::load(tx)?;
        app_purchase::demo::load(tx)?;
        app_valuation::demo::load(tx)
    })?;
    db.audit()?;
    db.run(&Ctx::system(), |tx| {
        let mut told = Vec::new();
        for id in tx.search(LINE, Domain::All)? {
            let mut line = Vec::new();
            for name in ["number", "account_id.code", "name", "partner_id.name"] {
                line.push(tx.text(LINE, id, name)?);
            }
            for name in ["debit", "credit"] {
                line.push(tx.dec(LINE, id, name)?.to_string());
            }
            told.push(line.join(" | "));
        }
        Ok(told)
    })
}

#[test]
fn without_a_project_the_books_are_the_same() -> Res<()> {
    assert_eq!(WITHOUT.len() + 2, standard::MODULES.len());
    let registry = mui::declare_models(WITHOUT, |_: &mut Builder| Ok(()))?;
    assert!(registry.field("job.job", "name").is_err());
    let with = books(standard::MODULES)?;
    assert!(with.len() > 500, "{}", with.len());
    assert_eq!(with, books(WITHOUT)?);
    Ok(())
}
