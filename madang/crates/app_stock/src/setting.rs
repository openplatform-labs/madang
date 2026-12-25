//! What a company allows in its warehouses.

use crate::{quant, refuse};
use app_base::company;
use mbase::{Dec, Res};
use mkernel::*;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(company::MODEL)
        .field(
            "allows_negative",
            boolean("마이너스 재고 허용").help(
                "켜면 장부에 없는 물건도 출고할 수 있습니다. 나중에 입고하면 수량과 원가가 맞춰집니다.",
            ),
        )
        .on_change(&["allows_negative"], keep_while_negative)
        .done()
}

pub(crate) fn allows_negative(tx: &mut Tx, company: Option<i64>) -> Res<bool> {
    match company {
        Some(company) => tx.sudo(|tx| tx.flag(company::MODEL, company, "allows_negative")),
        None => Ok(false),
    }
}

fn keep_while_negative(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.flag(company::MODEL, *id, "allows_negative")? {
            continue;
        }
        let negative = field("company_id")
            .eq(*id)
            .and(field("quantity").lt(Dec::ZERO));
        if let Some(quant) = tx.find(quant::MODEL, negative)? {
            let name = tx.label(quant::MODEL, quant)?;
            return Err(refuse(&format!(
                "'{name}'의 재고가 마이너스라서 끌 수 없습니다. 입고나 실사로 먼저 맞추십시오."
            )));
        }
    }
    Ok(())
}
