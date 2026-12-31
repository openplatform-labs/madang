//! What somebody expects, and the figures that were written down at the end of a month.

use super::STAGE;
use crate::{OWNER, cost, job, snapshot};
use mbase::Res;
use mkernel::{Domain, Tx, field, me};
use mui::*;

pub(super) fn screens(s: &mut Screens) {
    s.button(cost::MODEL, "expect", Button::new().icon(Icon::Edit));
    s.button(job::MODEL, "record", Button::new().icon(Icon::Archive));
    s.dialog(
        DialogView::new("job.expect", "앞으로 더 들 돈을 적습니다", cost::MODEL)
            .note(
                "이미 발주한 것과 쓴 것은 빼고 적습니다. 나중에 발주하면 그만큼 저절로 줄어듭니다.",
            )
            .param(Param::number("rest", "앞으로 더 들 돈(세금 제외)", 2).required())
            .param(Param::multiline("note", "까닭").required())
            .prefill(cost::prefill)
            .run("expect", "적기"),
    );
    s.dialog(
        DialogView::new("job.record", "월말 손익을 기록합니다", job::MODEL)
            .note("그날까지의 숫자를 적어 두고 봉인합니다. 기록한 뒤에는 고칠 수 없고, 그날까지의 진척과 시간도 더 적을 수 없습니다. 장부의 전표는 막지 않으니 마감한 뒤에 기록하십시오.")
            .param(Param::date("date", "기준일").required())
            .param(Param::multiline("note", "메모"))
            .prefill(snapshot::prefill)
            .run("record", "기록"),
    );
    s.change_list(job::MODEL, |list| {
        list.facet(Facet::new("late", "납기를 넘김", field("is_late").eq(true)))
            .facet(Facet::computed(
                "unrecorded",
                "지난달 손익 기록 없음",
                unrecorded,
            ))
    });
    snapshots(s);
    s.queue(
        Queue::new("job.record", "지난달 손익을 기록할 프로젝트", job::MODEL)
            .groups(&[OWNER])
            .facets(&["unrecorded"])
            .second("partner_id")
            .action("record")
            .empty("지난달 손익을 모두 기록했습니다."),
    );
}

/// Of the user, and going on already at the end of the last month.
fn unrecorded(tx: &mut Tx) -> Res<Domain> {
    let end = snapshot::last_month(tx.today())?;
    let recorded = field("snapshot_ids").any(field("date").ge(end));
    Ok(field("state")
        .eq(job::OPEN)
        .and(field("user_id").eq(me()))
        .and(field("date").le(end))
        .and(field("element_ids").is_set())
        .and(recorded.negate()))
}

fn snapshots(s: &mut Screens) {
    s.list(
        ListView::new(snapshot::MODEL, "월말 손익 기록")
            .stage(STAGE)
            .groups(&[OWNER])
            .columns(&["job_id", "date"])
            .column(Column::new("percent").hide_zero())
            .column(Column::new("contract").hide_zero())
            .column(Column::new("final").hide_zero())
            .column(Column::new("profit").hide_zero())
            .column(Column::new("by_id").hide_narrow())
            .column(Column::new("made_on").hide_narrow())
            .group_by(&["job_id", "date:month"])
            .no_new_button()
            .empty("기록이 없습니다. 프로젝트를 열어 '월말 손익 기록'을 누르십시오."),
    );
    s.form(
        FormView::new(snapshot::MODEL)
            .title("label")
            .facts(&["job_id", "date"])
            .fact_when("contract", field("contract").ne(0))
            .fact_when("final", field("total_id.is_foreseen").eq(true))
            .fact_when(
                "profit",
                field("total_id.is_foreseen")
                    .eq(true)
                    .and(field("contract").ne(0)),
            )
            .fact_when("percent", field("total_id.is_weighed").eq(true))
            .no_create()
            .no_copy()
            .no_delete()
            .locked_when(Domain::All)
            .section(
                Section::new("main", "기록")
                    .fields(&["by_id", "made_on"])
                    .item(Item::new("note").wide().when(field("note").is_set())),
            )
            .lines(
                Lines::new("line_ids", "작업별 원가와 예상(세금 제외)")
                    .column(LineField::new("number").narrow())
                    .column(LineField::new("name").wide())
                    .column(LineField::new("budget").hide_zero())
                    .column(LineField::new("promised").hide_zero())
                    .column(LineField::new("kept").hide_zero())
                    .column(LineField::new("spent").hide_zero())
                    .column(LineField::new("labour").hide_zero())
                    .column(LineField::new("percent").narrow().hide_zero())
                    .column(LineField::new("earned").hide_zero())
                    .column(LineField::new("final").hide_zero())
                    .readonly(),
            ),
    );
}
