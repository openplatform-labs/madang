//! How a product is billed, and what was bought of it.

use crate::{USER, line};
use app_base::product;
use mbase::Res;
use mkernel::*;

const BASES: [(&str, &str); 2] = [("received", "받은 만큼"), ("ordered", "주문한 만큼")];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(product::TEMPLATE)
        .field(
            "purchase_basis",
            choice("매입 청구 기준", &BASES)
                .required()
                .default("received")
                .help("물품에만 씁니다. 서비스는 언제나 주문한 만큼 청구받습니다."),
        )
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

fn show_purchases(_: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    Ok(Outcome::OpenList {
        model: line::MODEL.to_string(),
        domain: field("product_id").is_in(ids.to_vec()),
        title: "발주 내역".to_string(),
    })
}
