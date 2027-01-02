//! What we decide about the shops, and the orders that came from there.

use crate::order::{ACCEPTED, MEMBER, SUM};
use crate::{member, site};
use app_base::product;
use app_crm::{MANAGER, OWN};
use app_sale::order;
use mkernel::field;
use mui::*;

/// The stages of `app_sale` and of what its managers set.
const SALE: &str = "sale";
const SETUP: &str = "sales.setup";
/// The list of `app_sale` for what isn't confirmed yet.
const QUOTES: &str = "sale.quote";

pub(crate) fn screens(s: &mut Screens) {
    sites(s);
    members(s);
    documents(s);
}

fn sites(s: &mut Screens) {
    s.list(
        ListView::new(site::MODEL, "고객 매장")
            .stage(SETUP)
            .groups(&[MANAGER])
            .columns(&["name", "confirms_itself", "tells_stock"])
            .column(Column::new("company_id").hide_narrow())
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .new_button("새 매장")
            .empty("매장이 없습니다. 고객사가 직접 주문하게 할 때만 만드십시오."),
    );
    s.form(
        FormView::new(site::MODEL)
            .section(
                Section::new("main", "매장")
                    .note("초대한 고객만 들어오고, 가격은 그 고객의 가격표를 따르며, 외상으로 주문합니다.")
                    .fields(&["name", "company_id", "confirms_itself", "tells_stock"]),
            )
            .lines(
                Lines::new("catalog_ids", "보이는 상품")
                    .columns(&["name", "category_ids", "partner_ids", "is_closed"])
                    .empty("상품 묶음이 없어 고객에게 아무 상품도 보이지 않습니다."),
            ),
    );
}

fn members(s: &mut Screens) {
    s.list(
        ListView::new(member::MODEL, "고객 계정")
            .stage(SALE)
            .groups(&[MANAGER])
            .columns(&["email", "partner_id", "site_id", "role"])
            .column(Column::new("joined").hide_narrow())
            .facet(Facet::new(
                "waiting",
                "아직 들어오지 않음",
                field("joined").is_empty(),
            ))
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .group_by(&["customer_id", "site_id"])
            .new_button("새 고객 계정")
            .empty("고객 계정이 없습니다. 거래처의 담당자를 골라 만들고 초대합니다."),
    );
    s.form(
        FormView::new(member::MODEL)
            .no_copy()
            .no_delete()
            .facts(&["customer_id", "joined"])
            .hide("keep_invite")
            .section(
                Section::new("main", "고객 계정")
                    .note(
                        "이 계정으로는 고객 창구에만 들어갑니다. 업무 화면에는 들어올 수 없습니다.",
                    )
                    .fields(&["partner_id", "email", "site_id", "role", "sees_prices"])
                    .item(Item::new("invited_until").when(field("invited_until").is_set())),
            ),
    );
    s.dialog(
        DialogView::new(member::INVITED, "초대", member::MODEL)
            .note("지금 한 번만 보입니다. 이 글자를 그 사람에게만 전하십시오. 7일 안에 이것으로 비밀번호를 정하고 들어옵니다.")
            .param(Param::multiline("code", "초대 글자"))
            .run("keep_invite", "적어 두었습니다"),
    );
}

fn documents(s: &mut Screens) {
    s.change_form(order::MODEL, |form| {
        form.warning(
            Tone::Info,
            "고객이 직접 보낸 주문입니다. 확인하고 확정하십시오.",
            field(MEMBER).is_set().and(field("state").eq("sent")),
        )
        .section(
            Section::new("customer", "고객이 보낸 것")
                .when(field(MEMBER).is_set())
                .fields(&[MEMBER, ACCEPTED, SUM]),
        )
    });
    s.change_list(order::MODEL, |list| {
        list.facet(Facet::new("member", "고객이 보낸 주문", field(MEMBER).is_set()).group("source"))
    });
    s.change_list(QUOTES, |list| {
        let waiting = field(MEMBER).is_set().and(field("state").eq("sent"));
        list.facet(Facet::new("member", "고객이 보낸 주문", waiting).group("source"))
    });
    s.queue(
        Queue::new("commerce.order", "고객이 보낸 주문", QUOTES)
            .groups(&[OWN])
            .facets(&["member"])
            .sort("id")
            .second("partner_id")
            .owner("user_id")
            .amount("total")
            .action("confirm")
            .empty("확정을 기다리는 고객의 주문이 없습니다."),
    );
    s.change_form(product::TEMPLATE, |form| {
        form.section(
            Section::new("commerce", "고객 매장")
                .groups(&[MANAGER, app_base::PRODUCT_MANAGER])
                .item(Item::new(site::CATALOGS).wide()),
        )
    });
}
