//! What the books add to the screens of the stock, and the stock to those of the books.

use app_account::{READER, entry};
use app_base::product;
use app_stock::{MANAGER, transfer, value};
use mkernel::field;
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    s.change_list(value::MODEL, |list| {
        list.groups(&[MANAGER, READER])
            .after("transfer_id")
            .column(Column::new("entry_id").hide_narrow())
    });
    s.change_form(transfer::MODEL, |form| {
        form.after("line_ids").lines(
            Lines::new("value_ids", "재고 금액과 전표")
                .internal()
                .when(field("state").eq("done"))
                .groups(&[MANAGER, READER])
                .column(LineField::new("product_id").wide())
                .columns(&["quantity", "total", "correction"])
                .column(LineField::new("entry_id").linked().groups(&[READER]))
                .readonly()
                .empty("재고로 세지 않는 품목이라 금액이 없습니다."),
        )
    });
    s.change_form(entry::MODEL, |form| {
        form.after("balance").lines(
            Lines::new("stock_value_ids", "재고 금액 내역")
                .when(field("stock_value_ids").is_set())
                .column(LineField::new("product_id").wide())
                .column(LineField::new("transfer_id").linked())
                .columns(&["quantity", "correction", "total"])
                .readonly(),
        )
    });
    s.change_form(product::CATEGORY, |form| {
        form.change_section("accounts", |accounts| {
            accounts.item(
                Item::new("stock_worth")
                    .when(field("id").is_set())
                    .groups(&[MANAGER, READER]),
            )
        })
    });
}
