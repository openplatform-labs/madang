//! How large the figures of one record may be. A sum can't be larger than 10^15, and one record must not bring the pages
//! and reports there that add up those of everybody.

use mbase::{Dec, Error, Res};
use mkernel::Tx;

/// A thousand of them still fit into a sum.
const LIMIT: i64 = 1_000_000_000_000;

pub fn is_large(figure: Dec) -> Res<bool> {
    let limit = Dec::from_int(LIMIT)?;
    Ok(figure >= limit || figure <= limit.neg()?)
}

/// Refuses too large figures that somebody has typed. `fields` have the name and the label of each.
pub fn check(tx: &mut Tx, model: &str, id: i64, fields: &[(&str, &str)]) -> Res<()> {
    for (name, label) in fields {
        if is_large(tx.dec(model, id, name)?)? {
            return Err(Error::Invalid(format!(
                "'{label}'에 적은 수가 너무 큽니다. 1,000,000,000,000(1조)보다 작게 적어 주십시오."
            )));
        }
    }
    Ok(())
}

/// The same for what a document or a line of it comes to.
pub fn check_sums(tx: &mut Tx, model: &str, id: i64, fields: &[&str]) -> Res<()> {
    for name in fields {
        if is_large(tx.dec(model, id, name)?)? {
            return Err(Error::Invalid(
                "금액이 너무 큽니다. 문서 하나의 금액은 그 통화로도, 회사 통화로 바꾸어도 1,000,000,000,000(1조)보다 작아야 합니다. 수량과 단가를 확인하고, 맞으면 문서를 나누어 주십시오."
                    .to_string(),
            ));
        }
    }
    Ok(())
}
