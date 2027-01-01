//! What buying adds to the screens of the modules below.

use crate::{USER, line, order};
use app_account::entry;
use app_base::{company, partner, product};
use app_stock::{reorder, transfer};
use mkernel::field;
use mui::*;

/// What it asks of a company stands in the form of the company, at the administration.
pub(super) fn admin(s: &mut Screens) {
    s.change_form(company::MODEL, |form| {
        form.change_section("rules", |rules| {
            rules.item(Item::new("purchase_limit").hide_zero())
        })
    });
}

pub(super) fn screens(s: &mut Screens) {
    partners(s);
    products(s);
    s.change_form(transfer::MODEL, |form| {
        form.flow_of("purchase_id").change_section("main", |main| {
            main.after("origin").item(
                Item::new("purchase_id")
                    .when(field("purchase_id").is_set())
                    .groups(&[USER, app_account::READER]),
            )
        })
    });
    s.button(reorder::MODEL, "order", Button::new().icon(Icon::Plus));
    s.change_list(reorder::MODEL, |list| {
        list.after("suggested")
            .column(Column::new("planned").hide_zero().hide_narrow())
            .after("unit_id")
            .columns(&["vendor_id"])
            .bulk("order")
    });
    // Those who can't order see what is missing, without the button.
    s.change_queue("stock.short", |queue| queue.action("order"));
    bills(s);
}

fn partners(s: &mut Screens) {
    let is_vendor = field("is_vendor").eq(true);
    s.change_form(partner::MODEL, |form| {
        form.change_section("terms", |terms| {
            terms
                .item(Item::new("purchase_currency_id").when(is_vendor.clone()))
                .item(
                    Item::new("open_purchases")
                        .when(is_vendor.clone())
                        .groups(&[USER]),
                )
        })
        .related(Related::new(
            "purchases",
            "발주",
            order::MODEL,
            "partner_id",
        ))
    });
}

fn products(s: &mut Screens) {
    s.change_form(product::TEMPLATE, |form| {
        form.change_section("main", |main| {
            main.after("can_buy")
                .item(Item::new("purchase_basis").when(field("can_buy").eq(true)))
        })
    });
    s.change_form(product::MODEL, |form| {
        form.related(Related::new(
            "purchases",
            "발주 품목",
            line::MODEL,
            "product_id",
        ))
    });
}

fn bills(s: &mut Screens) {
    let is_draft = field("state").eq("draft");
    s.change_form(entry::MODEL, |form| {
        form.warning(
            Tone::Warn,
            "발주한 내용과 다릅니다. '발주와 다른 점'을 확인하고 맞으면 그대로 전기하십시오.",
            field("purchase_gaps").is_set().and(is_draft.clone()),
        )
        .after("main")
        .section(
            Section::new("purchase", "발주")
                .when(field("purchase_id").is_set())
                .groups(&[USER, app_account::READER])
                .item(Item::new("purchase_id"))
                .item(
                    Item::new("purchase_gaps")
                        .wide()
                        .when(field("purchase_gaps").is_set()),
                ),
        )
        .after("credit_match_ids")
        .lines(
            Lines::new("gap_entry_ids", "매입 가격 차이")
                .when(field("gap_entry_ids").is_set())
                .columns(&["date", "name", "origin", "book_total"])
                .readonly(),
        )
    });
    s.change_list("account.purchase", |list| {
        list.facet(Facet::new(
            "from_order",
            "발주에서",
            crate::bill::has_ordered(),
        ))
    });
}
