//! How a product is billed, and what was bought of it.

use crate::{USER, line};
use app_base::product;
use mbase::Res;
use mkernel::*;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(product::TEMPLATE)
        .field(
            "purchase_basis",
            choice("매입 청구 기준", &line::BASES)
                .required()
                .default("received")
                .help("서비스는 '금액으로'가 아니면 언제나 주문한 만큼 청구받습니다. '금액으로'는 외주처럼 나누어 청구받는 서비스에만 씁니다."),
        )
        .constraint(&["type", "purchase_basis"], check_basis)
        .done()?;
    b.extend(product::MODEL)
        .field(
            "purchase_line_ids",
            one2many("발주 품목", line::MODEL, "product_id"),
        )
        .action(
            Action::new("show_purchases", "발주 내역", show_purchases)
                .visible_when(field("can_buy").eq(true))
                .groups(&[USER])
                .read_only(),
        )
        .done()
}

fn check_basis(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(product::TEMPLATE, *id, "type")? == "goods"
            && tx.text(product::TEMPLATE, *id, "purchase_basis")? == line::BY_AMOUNT
        {
            return Err(crate::refuse(
                "물품의 '매입 청구 기준'은 '금액으로'일 수 없습니다. 서비스에만 씁니다.",
            ));
        }
    }
    Ok(())
}

fn show_purchases(_: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    Ok(Outcome::OpenList {
        model: line::MODEL.to_string(),
        domain: field("product_id").is_in(ids.to_vec()),
        title: "발주 내역".to_string(),
    })
}
