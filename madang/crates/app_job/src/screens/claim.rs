//! What is claimed of the customer, turn by turn.

use super::STAGE;
use crate::{OWNER, claim, job};
use app_sale::order;
use mbase::Res;
use mkernel::{Domain, Tx, field};
use mui::*;

pub(super) fn screens(s: &mut Screens) {
    s.button(job::MODEL, "claim", Button::new().icon(Icon::Money));
    s.button(job::MODEL, "release", Button::new().asks("job.release"));
    s.button(claim::MODEL, "ask", Button::new().icon(Icon::Send));
    s.button(claim::MODEL, "accept", Button::new().icon(Icon::Check));
    list(s);
    form(s);
    dialogs(s);
    home(s);
}

/// Written for a day that has come.
fn is_due(tx: &mut Tx) -> Res<Domain> {
    Ok(field("state")
        .eq(claim::DRAFT)
        .and(field("date").le(tx.today())))
}

fn list(s: &mut Screens) {
    s.list(
        ListView::new(claim::MODEL, "기성 청구")
            .stage(STAGE)
            .groups(&[OWNER])
            .columns(&["job_id", "label", "date"])
            .columns(&["percent"])
            .columns(&["claimed", "agreed"])
            .column(Column::new("receivable").hide_zero())
            .column(Column::new("held_open").hide_zero().hide_narrow())
            .columns(&["state", "invoice_state"])
            .facet_each("state")
            .facet(Facet::computed("due", "청구할 때가 됨", is_due))
            .facet(Facet::new("held", "유보금 남음", field("held_open").gt(0)))
            .group_by(&["job_id", "state", "invoice_state", "date:month"])
            .no_new_button()
            .empty("기성 청구가 없습니다. 프로젝트를 열어 '기성 청구'를 누르십시오."),
    );
}

fn form(s: &mut Screens) {
    let is_draft = || field("state").eq(claim::DRAFT);
    let is_accepted = || field("state").eq(claim::ACCEPTED);
    let has_no_bill = is_accepted().and(field("invoice_state").eq("none"));
    s.form(
        FormView::new(claim::MODEL)
            .title("label")
            .track("state", &[])
            .amount("이번에 받을 돈(세금 제외)", "receivable")
            .facts(&["job_id", "date", "percent", "invoice_state"])
            .next("ask")
            .next("accept")
            .next("bill")
            .edit_first_when(is_draft().and(field("claimed").eq(0)))
            .no_create()
            .no_copy()
            .locked_when(is_accepted())
            .warning(
                Tone::Info,
                "청구했습니다. 고객이 다르게 인정하면 '인정받은 기성'을 고친 뒤 '인정받음'을 누르십시오.",
                field("state").eq(claim::ASKED),
            )
            .warning(
                Tone::Warn,
                "이 기성의 송장이 취소되었거나 없습니다. 송장을 다시 만들거나 다시 작성하십시오.",
                has_no_bill,
            )
            .section(
                Section::new("main", "기성 청구")
                    .item(Item::new("job_id").readonly())
                    .item(Item::new("order_id").readonly())
                    .item(Item::new("date").readonly_when(is_draft().negate()))
                    .item(Item::new(claim::HELD))
                    .item(Item::new("note").wide()),
            )
            .lines(
                Lines::new("line_ids", "계약 품목(세금 제외)")
                    .column(LineField::new("name").wide())
                    .columns(&["contract", "before"])
                    .column(LineField::new("percent").readonly_when(is_draft().negate()))
                    .column(LineField::new("upto").readonly_when(is_draft().negate()))
                    .columns(&["claimed"])
                    .column(
                        LineField::new("agreed")
                            .when(is_draft().negate())
                            .readonly_when(is_accepted()),
                    )
                    .no_add()
                    .no_remove()
                    .empty("계약 품목이 없습니다."),
            )
            .totals(
                Totals::new()
                    .row("기성", "agreed")
                    .row("선급금 빼기", "deducted")
                    .row("유보금", "held")
                    .row("이번에 받을 돈(세금 제외)", "receivable")
                    .row("세액", "tax")
                    .total("세금을 더해 받을 돈", "payable"),
            ),
    );
}

fn dialogs(s: &mut Screens) {
    s.dialog(
        DialogView::new("job.claim", "어느 계약의 기성입니까?", job::MODEL)
            .note("이 프로젝트의 작업이 적힌 계약이 여럿입니다. 기성은 계약마다 따로 청구합니다.")
            .param(
                Param::record("order", "계약", order::MODEL)
                    .limit_to(field("state").eq("confirmed"))
                    .required(),
            )
            .run("claim", "청구 만들기"),
    );
    s.dialog(
        DialogView::new("job.release", "유보금을 받을 날을 정합니다", job::MODEL)
            .note("이 프로젝트의 송장에 남아 있는 유보금 모두에 적습니다. 준공 검사나 하자 기간이 끝나는 날입니다.")
            .param(Param::date("date", "받을 날").required())
            .run("release", "정하기"),
    );
}

fn home(s: &mut Screens) {
    s.queue(
        Queue::new("job.claim", "청구할 기성", claim::MODEL)
            .groups(&[OWNER])
            .facets(&["due"])
            .sort("date")
            .second("job_id")
            .amount("claimed")
            .due("date")
            .empty("지금 청구할 기성이 없습니다."),
    );
}
