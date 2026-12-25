use super::CATEGORY;
use mbase::Res;
use mkernel::*;

pub(super) fn seed(tx: &mut Tx) -> Res<()> {
    for (key, name) in [("goods", "상품"), ("service", "서비스")] {
        let vals = vals! { "name" => name };
        tx.seed(&format!("base.category/{key}"), CATEGORY, vals)?;
    }
    Ok(())
}
