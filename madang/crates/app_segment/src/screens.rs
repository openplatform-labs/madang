//! The segments and what gives them, and the segment on the lines of the other documents.

use crate::OWNER;
use crate::axis::OF;
use crate::{first, missing, report, segment, settings, shift};
use app_account::{READER, entry, settings::MODEL as SETTINGS};
use app_job::job;
use app_purchase::order;
use app_stock::transfer;
use mkernel::{Domain, field};
use mui::*;

/// The stage of `app_account` for what its managers set.
const SETUP: &str = "account.setup";

/// Only where the company has segments.
fn has_segments() -> Domain {
    field("company_id.has_segments").eq(true)
}

pub(crate) fn screens(s: &mut Screens) {
    segments(s);
    firsts(s);
    documents(s);
    ledger(s);
    report::screens(s);
}

fn segments(s: &mut Screens) {
    s.list(
        ListView::new(segment::MODEL, "부문")
            .stage(SETUP)
            .groups(&[READER])
            .columns(&["full_name", "user_id"])
            .column(Column::new("company_id").hide_narrow())
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .new_button("새 부문")
            .empty("부문이 없습니다. 손익을 따로 볼 사업부가 있을 때만 만드십시오."),
    );
    s.form(
        FormView::new(segment::MODEL)
            .facts(&["user_id"])
            .section(
                Section::new("main", "부문")
                    .note("문서는 아래에 다른 부문이 없는 부문에만 붙습니다.")
                    .fields(&["name", "parent_id", "user_id", "company_id"]),
            )
            .lines(
                Lines::new("child_ids", "아래 부문")
                    .columns(&["name", "user_id"])
                    .when(field("child_ids").is_set())
                    .readonly(),
            ),
    );
    s.change_form(SETTINGS, |form| {
        form.section(
            Section::new("segments", "부문")
                .when(has_segments())
                .fields(&[settings::SINCE, settings::COMMON, settings::MISSING]),
        )
    });
}

fn firsts(s: &mut Screens) {
    s.list(
        ListView::new(first::MODEL, "처음 부문")
            .stage(SETUP)
            .groups(&[READER])
            .columns(&["by", "label", OF])
            .column(Column::new("company_id").hide_narrow())
            .facet_each("by")
            .group_by(&["by", OF])
            .new_button("새 처음 부문")
            .empty("정한 것이 없습니다. 상품 분류부터 정하면 줄의 대부분이 저절로 정해집니다."),
    );
    let mut main = Section::new("main", "처음 부문")
        .note("이미 적은 줄은 바뀌지 않습니다. 다음에 적는 줄부터 씁니다.")
        .fields(&["by"]);
    for (key, _, name) in first::BY {
        main = main.item(Item::new(name).when(field("by").eq(key)));
    }
    s.form(FormView::new(first::MODEL).section(main.fields(&[OF, "company_id"])));
}

fn column() -> LineField {
    LineField::new(OF).internal().when(has_segments())
}

fn documents(s: &mut Screens) {
    s.change_form(job::MODEL, |form| {
        form.change_section("main", |main| {
            main.item(Item::new(OF).internal().when(has_segments()))
        })
    });
    s.change_list(job::MODEL, |list| {
        list.column(Column::new(OF).hide_narrow()).group_by(&[OF])
    });
    for model in [order::MODEL, app_sale::order::MODEL] {
        s.change_form(model, |form| {
            form.change_lines("line_ids", |lines| lines.after("name").column(column()))
        });
    }
    s.change_form(transfer::MODEL, |form| {
        form.change_lines("move_ids", |lines| {
            lines.after("product_id").column(column().readonly())
        })
    });
    s.change_form(entry::MODEL, |form| {
        form.change_lines("item_ids", |lines| {
            lines.after("account_id").column(column())
        })
        .change_lines("line_ids", |lines| lines.after("name").column(column()))
    });
}

fn ledger(s: &mut Screens) {
    s.change_list(entry::LINE, |list| {
        list.groups(&[READER, OWNER])
            .column(Column::new(OF).hide_narrow())
            .group_by(&[OF])
            .facet(Facet::computed(missing::FACET, missing::TITLE, missing::all).group("segment"))
            .bulk(shift::ACTION)
    });
    s.change_form(entry::LINE, |form| {
        form.change_section("main", |main| {
            main.item(Item::new(OF).when(has_segments()))
                .item(Item::new(shift::MOVED).when(field(shift::MOVED).is_set()))
        })
    });
    s.dialog(
        DialogView::new(shift::DIALOG, "다른 부문으로 옮깁니다", entry::LINE)
            .note("고른 줄은 그대로 두고, 같은 계정을 한 부문에서 빼고 다른 부문에 더하는 전표를 만들어 전기합니다. 그 줄을 되돌린 환불과 역분개도 함께 옮깁니다.")
            .param(
                Param::record("segment", "옮길 부문", segment::MODEL)
                    .limit_to(segment::usable())
                    .required(),
            )
            .param(
                Param::date("date", "날짜")
                    .required()
                    .help("옮긴 금액이 이날부터 새 부문의 것이 됩니다. 마감한 기간은 고를 수 없습니다."),
            )
            .param(
                Param::text("reason", "사유")
                    .placeholder("부서를 잘못 적음")
                    .required(),
            )
            .prefill(shift::start)
            .run(shift::ACTION, "옮기기"),
    );
}
