use super::MODEL;
use mbase::Res;
use mkernel::*;

pub(super) fn seed(tx: &mut Tx) -> Res<()> {
    let won = tx.xid("base.currency/KRW")?;
    let vals = vals! { "name" => "기본 가격표", "currency_id" => won, "sequence" => 100 };
    tx.seed("base.pricelist", MODEL, vals)?;
    Ok(())
}
