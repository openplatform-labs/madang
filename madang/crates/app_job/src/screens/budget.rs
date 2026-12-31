//! The budgets, the orders that exceed them, and who has to decide about these.

use super::STAGE;
use crate::{MANAGER, OWNER, budget, control, overrun};
use app_base::company;
use app_purchase::order;
use mkernel::{Domain, field};
use mui::*;

/// What to do about an order over the budget stands in the form of the company, at the administration.
pub(crate) fn admin(s: &mut Screens) {
    s.change_form(company::MODEL, |form| {
        form.change_section("rules", |rules| {
            rules.item(Item::new(control::RULE).when(field("has_jobs").eq(true)))
        })
    });
}

pub(super) fn screens(s: &mut Screens) {
    budgets(s);
    overruns(s);
    orders(s);
    home(s);
}

fn budgets(s: &mut Screens) {
    s.button(budget::MODEL, "approve", Button::new().icon(Icon::Check));
    s.button(budget::MODEL, "back", Button::new().asks("job.back"));
    s.list(
        ListView::new(budget::MODEL, "실행예산")
            .stage(STAGE)
            .groups(&[OWNER])
            .columns(&["job_id", "label"])
            .column(Column::new("reason").hide_narrow())
            .columns(&["total"])
            .column(Column::new("approved_by_id").hide_narrow())
            .column(Column::new("approved_on").hide_narrow())
            .columns(&["state"])
            .facet_each("state")
            .group_by(&["job_id", "state"])
            .no_new_button()
            .empty("실행예산이 없습니다. 프로젝트를 열어 '예산 짜기'를 누르십시오."),
    );
    let is_open = field("state").eq(budget::DRAFT);
    s.form(
        FormView::new(budget::MODEL)
            .title("label")
            .track("state", &[])
            .amount("합계", "total")
            .facts(&["job_id", "approved_by_id", "approved_on"])
            .next("ask")
            .next("approve")
            .edit_first_when(is_open.clone().and(field("total").eq(0)))
            .no_create()
            .no_copy()
            .locked_when(is_open.negate())
            .warning(
                Tone::Info,
                "승인한 예산이라 고칠 수 없습니다. 바꾸려면 프로젝트에서 '예산 바꾸기'를 누르십시오.",
                field("state").eq(budget::APPROVED),
            )
            .warning(
                Tone::Warn,
                "승인을 기다립니다. 승인하기 전까지는 앞의 예산으로 셉니다.",
                field("state").eq(budget::WAITING),
            )
            .section(
                Section::new("main", "실행예산")
                    .item(Item::new("job_id").readonly())
                    .item(Item::new("reason").wide()),
            )
            .lines(
                Lines::new("line_ids", "작업별 금액(세금 제외)")
                    .column(LineField::new("element_id").wide())
                    .column(LineField::new("before").hide_zero().readonly())
                    .column(LineField::new("amount"))
                    .column(LineField::new("note"))
                    .empty("작업이 없습니다."),
            ),
    );
    s.dialog(
        DialogView::new("job.back", "예산을 다시 작성하게 합니다", budget::MODEL)
            .param(Param::multiline("reason", "까닭"))
            .run("back", "되돌리기"),
    );
}

fn overruns(s: &mut Screens) {
    s.button(overrun::MODEL, "approve", Button::new().icon(Icon::Check));
    s.button(
        overrun::MODEL,
        "reject",
        Button::new().danger().asks("job.reject"),
    );
    s.list(
        ListView::new(overrun::MODEL, "예산을 넘는 발주")
            .stage(STAGE)
            .groups(&[OWNER])
            .columns(&["job_id", "label", "partner_id"])
            .columns(&["amount", "over"])
            .column(Column::new("asked_by_id").hide_narrow())
            .column(Column::new("asked_on").hide_narrow())
            .columns(&["state"])
            .facet_each("state")
            .group_by(&["job_id", "state", "partner_id"])
            .no_new_button()
            .empty("예산을 넘는 발주가 없습니다."),
    );
    s.form(
        FormView::new(overrun::MODEL)
            .title("label")
            .track("state", &["rejected", "noted", "seen", "dropped"])
            .amount("넘는 금액", "over")
            .facts(&["job_id", "asked_by_id", "asked_on"])
            .next("approve")
            .next("see")
            .no_create()
            .no_copy()
            .no_delete()
            .locked_when(Domain::All)
            .section(Section::new("main", "금액(세금 제외)").fields(&[
                "element_id",
                "partner_id",
                "budget",
                "amount",
                "over",
            ]))
            .section(
                Section::new("decided", "정한 것")
                    .when(field("decided_on").is_set())
                    .fields(&["decided_by_id", "decided_on"])
                    .item(Item::new("reason").wide().when(field("reason").is_set())),
            ),
    );
    s.dialog(
        DialogView::new(
            "job.reject",
            "예산을 넘는 발주를 반려합니다",
            overrun::MODEL,
        )
        .note("발주하는 사람이 까닭을 발주의 이력에서 봅니다. 금액을 적으면 그 사람도 알게 됩니다.")
        .param(Param::multiline("reason", "반려하는 까닭").required())
        .run("reject", "반려"),
    );
}

fn orders(s: &mut Screens) {
    let stands = |state: &str| field(control::STANDING).eq(state);
    s.change_form(order::MODEL, |form| {
        form.warning(
            Tone::Warn,
            "프로젝트 작업의 예산을 넘는 발주라서 승인을 기다립니다. 승인되면 알림이 오고, 그때 발주합니다.",
            stands("asked"),
        )
        .warning(
            Tone::Info,
            "프로젝트 작업의 예산을 넘는 것을 승인받았습니다.",
            stands("approved").and(field("state").is_in(["draft", "sent", "to_approve"])),
        )
        .warning(
            Tone::Bad,
            "예산을 넘는 것을 반려했습니다. 까닭은 이력에 있습니다.",
            stands("rejected"),
        )
        .warning(
            Tone::Warn,
            "프로젝트 작업의 예산을 넘은 발주입니다. 프로젝트 책임자에게 알렸습니다.",
            stands("over"),
        )
    });
}

fn home(s: &mut Screens) {
    s.queue(
        Queue::new("job.overrun", "예산 초과 승인", overrun::MODEL)
            .first()
            .groups(&[MANAGER])
            .facets(&["state:asked"])
            .sort("asked_on")
            .second("job_id")
            .amount("over")
            .action("approve")
            .empty("예산 초과를 승인할 발주가 없습니다."),
    );
    s.queue(
        Queue::new("job.budget", "승인할 예산", budget::MODEL)
            .groups(&[MANAGER])
            .facets(&["state:waiting"])
            .second("reason")
            .amount("total")
            .action("approve")
            .empty("승인을 기다리는 예산이 없습니다."),
    );
    s.queue(
        Queue::new("job.over", "예산을 넘은 발주", overrun::MODEL)
            .groups(&[OWNER])
            .facets(&["state:noted"])
            .sort("asked_on")
            .second("job_id")
            .amount("over")
            .action("see")
            .empty("예산을 넘은 발주가 없습니다."),
    );
}
