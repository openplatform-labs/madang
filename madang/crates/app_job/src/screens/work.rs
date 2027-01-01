//! The elements: when they are worked on, how far they are, and who has to say it.

use super::STAGE;
use crate::{OWNER, USER, element, job, progress, time};
use mbase::Res;
use mkernel::{Domain, Tx, field, me};
use mui::*;

pub(super) fn screens(s: &mut Screens) {
    s.button(element::MODEL, "measure", Button::new().icon(Icon::Check));
    list(s);
    form(s);
    dialogs(s);
    s.queue(
        Queue::new(
            "job.measure",
            "이번 주에 진척을 적지 않은 작업",
            element::MODEL,
        )
        .groups(&[USER])
        .facets(&["unmeasured"])
        .sort("job_id desc, place")
        .second("job_id")
        .due("ends")
        .action("measure")
        .empty("이번 주에 적을 진척은 다 적었습니다."),
    );
}

/// What should be going on and nobody has looked at since Monday, for whoever may say how far it is.
fn unmeasured(tx: &mut Tx) -> Res<Domain> {
    let today = tx.today();
    let monday =
        today.add_days(1i32.saturating_sub(i32::try_from(today.weekday()).unwrap_or(1)))?;
    let is_quiet = field("measured_on")
        .is_empty()
        .or(field("measured_on").lt(monday));
    let has_begun = field("begun_on").is_set().or(field("starts").le(today));
    let helps = field("job_id.member_ids")
        .eq(me())
        .and(field("way").ne(progress::DIRECT));
    Ok(field("is_leaf")
        .eq(true)
        .and(field("job_id.state").eq(job::OPEN))
        .and(field("finished_on").is_empty())
        // What a team finishes writes itself.
        .and(field("way").ne(progress::TASKS))
        .and(is_quiet)
        .and(has_begun)
        .and(field("job_id.user_id").eq(me()).or(helps)))
}

fn list(s: &mut Screens) {
    s.list(
        ListView::new(element::MODEL, "작업과 일정")
            .stage(STAGE)
            .groups(&[USER])
            .columns(&["job_id", "number", "name"])
            .column(Column::new("kind_id").hide_narrow())
            .column(Column::new("starts"))
            .column(Column::new("ends").due_while(field("finished_on").is_empty()))
            .column(Column::new("percent").hide_zero())
            .column(Column::new("measured_on").hide_narrow())
            .gantt(
                GanttView::between("starts", "ends")
                    .title("name")
                    .group("job_id.label")
                    .level("level")
                    .percent("percent")
                    .sum("is_sum")
                    .fixed("start_set")
                    .badges(&["is_late", "is_clash"])
                    .after("before_ids", "before_id"),
            )
            .opens_as(Mode::Gantt)
            .mark(Tone::Bad, field("is_late").eq(true))
            .mark(Tone::Warn, field("is_clash").eq(true))
            .facet(Facet::new(
                "mine",
                "내가 책임자",
                field("job_id.user_id").eq(me()),
            ))
            .facet(Facet::new("late", "늦음", field("is_late").eq(true)))
            .facet(Facet::computed(
                "unmeasured",
                "이번 주에 진척 없음",
                unmeasured,
            ))
            .group_by(&["job_id", "kind_id"])
            .no_new_button()
            .empty("작업이 없습니다. 프로젝트를 열어 작업을 나누십시오."),
    );
}

fn form(s: &mut Screens) {
    let is_leaf = || field("is_leaf").eq(true);
    let by = |way: &str| is_leaf().and(field("way").eq(way));
    s.form(
        FormView::new(element::MODEL)
            .title("name")
            .facts(&["job_id", "number", "kind_id"])
            .fact_when("percent", is_leaf())
            .next("measure")
            .related(Related::new(
                "purchases",
                "발주",
                app_purchase::order::MODEL,
                "line_ids.job_element_id",
            ))
            .related(Related::new("hours", "투입 시간", time::MODEL, "element_id"))
            .warning(
                Tone::Bad,
                "끝날 날이 지났는데 진척이 100%가 아닙니다. 뒤의 작업은 오늘 끝나는 것으로 보고 밀었습니다.",
                field("is_late").eq(true),
            )
            .warning(
                Tone::Warn,
                "고정한 시작일이 앞의 작업이 끝나는 날보다 빠릅니다. 날은 그대로 두었습니다.",
                field("is_clash").eq(true),
            )
            .section(
                Section::new("main", "작업")
                    .item(Item::new("job_id").once())
                    .fields(&["name", "parent_id", "kind_id", "sequence"]),
            )
            .section(
                Section::new("dates", "일정")
                    .item(Item::new("days").when(is_leaf()))
                    .item(Item::new("start_set").when(is_leaf()))
                    .fields(&["starts", "ends"]),
            )
            .section(
                Section::new("progress", "진척")
                    .when(is_leaf())
                    .fields(&["way"])
                    .item(Item::new("goal").when(by(progress::QUANTITY)))
                    .item(Item::new("goal_unit").when(by(progress::QUANTITY)))
                    .fields(&["percent", "measured_on", "begun_on", "finished_on"]),
            )
            .lines(
                Lines::new("step_ids", "진척을 재는 단계")
                    .when(by(progress::STEPS))
                    .column(LineField::new("name").wide())
                    .column(LineField::new("share"))
                    .sequence("sequence")
                    .empty("단계가 없습니다. 몫을 모두 더해 100이 되게 나누십시오."),
            )
            .lines(
                Lines::new("before_ids", "먼저 끝나야 하는 작업")
                    .when(is_leaf())
                    .column(LineField::new("before_id").wide())
                    .column(LineField::new("lag"))
                    .empty("앞의 작업이 없습니다. 프로젝트의 시작일이나 고정한 날에 시작합니다."),
            )
            .lines(
                Lines::new("progress_ids", "진척의 기록")
                    .when(field("progress_ids").is_set())
                    .columns(&["date"])
                    .column(LineField::new("percent").narrow())
                    .column(LineField::new("what"))
                    .column(LineField::new("note").wide())
                    .columns(&["by_id"])
                    .readonly(),
            )
            .lines(
                Lines::new("time_ids", "투입 시간")
                    .when(field("time_ids").is_set())
                    .columns(&["date", "user_id"])
                    .column(LineField::new("grade_id").groups(&[OWNER]))
                    .columns(&["hours"])
                    .column(LineField::new("cost").groups(&[OWNER]))
                    .column(LineField::new("note").wide())
                    .readonly(),
            )
            .lines(
                Lines::new("outlook_ids", "사람이 적은 남은 예상")
                    .internal()
                    .groups(&[OWNER])
                    .when(field("outlook_ids").is_set())
                    .columns(&["date", "is_off"])
                    .column(LineField::new("rest"))
                    .column(LineField::new("upto"))
                    .column(LineField::new("note").wide())
                    .columns(&["by_id"])
                    .readonly(),
            ),
    );
}

fn dialogs(s: &mut Screens) {
    let by = |way: &str| -> Domain { field("way").eq(way) };
    let steps = vec![
        Param::text("step", "단계").readonly(),
        Param::check("is_done", "끝남"),
    ];
    s.dialog(
        DialogView::new("job.measure", "진척을 적습니다", element::MODEL)
            .note("처음부터 지금까지의 모두를 적습니다. 적은 것은 고치지 않고, 같은 날로 다시 적으면 나중 것으로 셉니다.")
            .param(Param::date("date", "잰 날").required())
            .param(Param::number("done", "한 수량(누계)", 4).when(by(progress::QUANTITY)))
            .param(Param::table("steps", "끝난 단계", steps).when(by(progress::STEPS)))
            .param(Param::number("percent", "진척(%)", 2).when(by(progress::DIRECT)))
            .param(
                Param::multiline("note", "근거")
                    .help("책임자가 비율을 적을 때는 무엇을 보고 정했는지 꼭 적습니다."),
            )
            .prefill(progress::prefill)
            .run("measure", "적기"),
    );
}
