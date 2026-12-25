use super::MODEL;
use crate::country;
use mbase::Res;
use mkernel::*;

/// The kernel makes the first company before there are any currencies.
pub(super) fn seed(tx: &mut Tx) -> Res<()> {
    let company = tx.xid("base.company")?;
    if tx.link(MODEL, company, "currency_id")?.is_none() {
        let won = tx.xid("base.currency/KRW")?;
        tx.set(MODEL, company, "currency_id", won)?;
    }
    if tx.link(MODEL, company, "partner_id")?.is_some()
        && tx.link(MODEL, company, "country_id")?.is_none()
    {
        let korea = country::by_code(tx, country::KOREA)?;
        tx.set(MODEL, company, "country_id", korea)?;
    }
    Ok(())
}
