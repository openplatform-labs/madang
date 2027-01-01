//! What the stock adds to the screens of `app_base`.

use crate::{MANAGER, line, quant};
use app_base::{company, product};
use mkernel::field;
use mui::*;

/// What it asks of a company stands in the form of the company, at the administration.
pub(super) fn admin(s: &mut Screens) {
    s.change_form(company::MODEL, |form| {
        form.change_section("rules", |rules| rules.fields(&["allows_negative"]))
    });
}

pub(super) fn screens(s: &mut Screens) {
    let is_stocked = field("is_stocked").eq(true);
    s.change_list(product::MODEL, |list| {
        list.after("unit_id")
            .columns(&["on_hand"])
            .column(Column::new("free").hide_narrow())
            .column(Column::new("forecast").hide_narrow())
    });
    s.change_form(product::MODEL, |form| {
        form.after("main")
            .section(
                Section::new("stock", "재고")
                    .when(is_stocked.clone())
                    .fields(&["on_hand", "free", "coming", "going", "forecast"])
                    .fields(&["tracking"])
                    .item(Item::new("stock_value").groups(&[MANAGER])),
            )
            .related(Related::new(
                "stock",
                "재고 위치",
                quant::MODEL,
                "product_id",
            ))
            .related(Related::new(
                "moved",
                "입출고 내역",
                line::MODEL,
                "product_id",
            ))
    });
    s.change_form(product::TEMPLATE, |form| {
        form.change_section("main", |main| {
            main.after("is_stocked")
                .item(Item::new("tracking").when(field("is_stocked").eq(true)))
        })
    });
}
