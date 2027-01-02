//! What we decide about the channels and their sites, and the orders that came from there.

use crate::order::{ACCEPTED, APPROVER, CHANNEL, MEMBER, SUM};
use crate::{channel, member, quote, site};
use app_base::{partner, product};
use app_crm::{MANAGER, OWN};
use app_sale::order;
use mkernel::field;
use mui::*;

/// The stages of `app_sale` and of what its managers set.
const SALE: &str = "sale";
const SETUP: &str = "sales.setup";
/// The list of `app_sale` for what isn't confirmed yet.
pub(crate) const QUOTES: &str = "sale.quote";

pub(crate) fn screens(s: &mut Screens) {
    channels(s);
    sites(s);
    members(s);
    documents(s);
    quote::screens(s);
    crate::evidence::screens(s);
}

fn channels(s: &mut Screens) {
    s.list(
        ListView::new(channel::MODEL, "판매 채널")
            .stage(SETUP)
            .groups(&[MANAGER])
            .columns(&["name", "kind", "pricelist_id", "warehouse_id"])
            .column(Column::new("confirms_itself").hide_narrow())
            .column(Column::new("company_id").hide_narrow())
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .new_button("새 채널")
            .empty("채널이 없습니다. 고객이 직접 주문하게 하거나, 전화 주문을 따로 세려 할 때 만드십시오."),
    );
    let at_site = || field("kind").eq(channel::SITE);
    s.form(
        FormView::new(channel::MODEL)
            .section(
                Section::new("main", "판매 채널")
                    .note("상품과 재고, 장부는 한 벌이고, 채널은 누구에게 어떤 조건으로 파는지를 정합니다.")
                    .fields(&["name", "kind", "company_id"]),
            )
            .section(
                Section::new("terms", "파는 조건")
                    .when(at_site())
                    .note("초대한 고객만 들어오고, 외상으로 주문합니다.")
                    .fields(&["pricelist_id", "warehouse_id", "confirms_itself"])
                    .fields(&[channel::TAKES_QUOTES, "tells_stock"])
                    .item(Item::new(channel::CATALOGS).wide()),
            ),
    );
    s.list(
        ListView::new(channel::CATALOG, "상품 묶음")
            .stage(SETUP)
            .groups(&[MANAGER])
            .columns(&["name", "category_ids", "partner_ids", "is_closed"])
            .column(Column::new("company_id").hide_narrow())
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .new_button("새 상품 묶음")
            .empty("상품 묶음이 없습니다. 고객에게 보일 상품을 모아 채널에 넣습니다."),
    );
    s.form(
        FormView::new(channel::CATALOG).section(
            Section::new("main", "상품 묶음")
                .note("채널에 넣어야 보입니다. 상품 하나씩은 상품 화면에서 넣습니다.")
                .fields(&[
                    "name",
                    "company_id",
                    "category_ids",
                    "partner_ids",
                    "is_closed",
                ]),
        ),
    );
}

fn sites(s: &mut Screens) {
    s.list(
        ListView::new(site::MODEL, "고객 사이트")
            .stage(SETUP)
            .groups(&[MANAGER])
            .columns(&["name", "channel_id", "code"])
            .column(Column::new("company_id").hide_narrow())
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .new_button("새 사이트")
            .empty("사이트가 없습니다. 판매 채널을 먼저 만들고, 그것을 고객에게 열 때 만드십시오."),
    );
    s.form(
        FormView::new(site::MODEL)
            .section(
                Section::new("main", "고객 사이트")
                    .note("채널을 고객에게 여는 화면입니다. 주소와 로고, 색은 고객 사이트의 프로그램을 켤 때 정합니다.")
                    .fields(&["name"])
                    .item(Item::new("code").when(field("code").is_set())),
            )
            // Often has the same name, which the first section would not say again.
            .section(Section::new("channel", "여는 채널").fields(&["channel_id"])),
    );
}

fn members(s: &mut Screens) {
    s.list(
        ListView::new(member::MODEL, "고객 계정")
            .stage(SALE)
            .groups(&[MANAGER])
            .columns(&["email", "partner_id", "channel_ids", "role"])
            .column(Column::new("joined").hide_narrow())
            .facet(Facet::new(
                "waiting",
                "아직 들어오지 않음",
                field("joined").is_empty(),
            ))
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .group_by(&["customer_id"])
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
                    .fields(&["partner_id", "email", "channel_ids", "role", "sees_prices"])
                    .item(Item::new(member::ALONE).when(field("role").ne(member::VIEWER)))
                    .item(
                        Item::new(member::ALONE_LIMIT).when(
                            field("role")
                                .ne(member::VIEWER)
                                .and(field(member::ALONE).eq(member::UP_TO)),
                        ),
                    )
                    .fields(&["company_id"])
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

/// What a customer has said yes to, and waits for us.
fn sent() -> mkernel::Domain {
    field(MEMBER)
        .is_set()
        .and(field("state").eq("sent"))
        .and(field(ACCEPTED).is_set())
}

fn documents(s: &mut Screens) {
    s.change_form(order::MODEL, |form| {
        form.warning(
            Tone::Info,
            "고객이 직접 보낸 주문입니다. 확인하고 확정하십시오.",
            sent(),
        )
        .section(
            Section::new("customer", "고객이 보낸 것")
                .when(field(MEMBER).is_set())
                .fields(&[MEMBER])
                .item(Item::new(APPROVER).when(field(APPROVER).is_set()))
                .fields(&[ACCEPTED, SUM]),
        )
        .section(
            Section::new("channel", "판매 채널")
                .when(field(CHANNEL).is_set().or(field(MEMBER).is_set()))
                .fields(&[CHANNEL]),
        )
    });
    s.change_list(order::MODEL, |list| {
        let unknown = field(MEMBER).is_set().and(field(CHANNEL).is_empty());
        list.facet(Facet::new("member", "고객이 보낸 주문", field(MEMBER).is_set()).group("source"))
            .facet(Facet::new("no_channel", "어느 채널인지 모름", unknown))
            .group_by(&[CHANNEL])
    });
    s.change_list(QUOTES, |list| {
        list.facet(Facet::new("member", "고객이 보낸 주문", sent()).group("source"))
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
    s.change_form(partner::MODEL, |form| {
        form.section(
            Section::new("commerce", "고객 사이트")
                .groups(&[MANAGER])
                .when(partner::may_buy().and(field("parent_id").is_empty()))
                .fields(&[member::OWN_APPROVAL]),
        )
    });
    s.change_form(product::TEMPLATE, |form| {
        form.section(
            Section::new("commerce", "고객에게 보이기")
                .groups(&[MANAGER, app_base::PRODUCT_MANAGER])
                .item(Item::new(channel::CATALOGS).wide()),
        )
    });
}
