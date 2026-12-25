use super::{INQUIRIES, MODEL, OPEN, STEPS, is_due, mine_to_do};
use crate::lead::STALLED_AFTER;
use mbase::Res;
use mkernel::{Domain, Tx, field, me, today};
use mui::*;

pub(super) fn screens(s: &mut Screens) {
    s.list(chances());
    s.list(steps());
    s.list(inquiries());
}

fn chances() -> ListView {
    let list = ListView::new(MODEL, "기회")
        .stage("crm")
        .only(field("partner_id").is_set())
        .columns(&["name", "partner_id", "column_id"])
        .column(Column::new("expected_revenue").sum().hide_zero())
        .column(Column::new("weighted").sum().hide_zero().hide_narrow())
        .column(Column::new("next_action").hide_narrow())
        .column(Column::new("next_date").due())
        .column(Column::new("close_date").hide_narrow())
        .column(Column::new("user_id").hide_narrow())
        .column(Column::new("tag_ids").hide_narrow())
        .facet_each("state");
    with_people(list)
        .facet(late())
        .facet(Facet::new("today", "오늘", field("next_date").eq(today())).group("when"))
        .facet(no_next())
        .facet(Facet::computed("stalled", "오래 멈춤", stalled).group("when"))
        .facet(Facet::new(
            "important",
            "중요",
            field("is_important").eq(true),
        ))
        .facet(Facet::computed("closing", "이번 달 수주 예정", closing))
        .selected(&["state:open"])
        .sort("next_date, id desc")
        .group_by(&[
            "column_id",
            "user_id",
            "team_id",
            "commercial_id",
            "close_date:month",
            "closed_on:month",
        ])
        .bulk("take")
        .bulk("assign")
        .bulk("merge")
        .bulk("lose")
        .board(
            BoardView::by("column_id")
                .title("name")
                .second("partner_id")
                .amount("expected_revenue")
                .note(&["next_action", "user_id"])
                .badges(&["next_date", "next_state", "is_important", "tag_ids"])
                .fold_field("is_folded")
                .moves(Moves::action("move")),
        )
        .chart(
            ChartView::bar("column_id")
                .sum("expected_revenue")
                .series("user_id")
                .stacked(),
        )
        .opens_as(Mode::Board)
        .new_button("새 기회")
        .empty("기회가 없습니다. 첫 기회를 적으십시오.")
}

fn steps() -> ListView {
    let list = ListView::new(MODEL, "다음 행동")
        .named(STEPS)
        .stage("crm")
        .only(field("state").eq(OPEN))
        .columns(&["name", "next_step"])
        .column(Column::new("next_date").due())
        .columns(&["who"])
        .column(Column::new("contact_name").hide_narrow())
        .column(Column::new("phone").hide_narrow())
        .column(Column::new("expected_revenue").hide_zero().hide_narrow())
        .column(Column::new("user_id").hide_narrow())
        .facet(Facet::new("todo", "오늘 할 것", mine_to_do().and(is_due())))
        .facet(Facet::new("mine", "내가 할 것", mine_to_do()).group("who"))
        .facet(late())
        .facet(Facet::computed("week", "7일 안", within_a_week).group("when"))
        .facet(no_next())
        .facet(Facet::computed("stalled", "오래 멈춤", stalled).group("when"));
    list.selected(&["mine"])
        .sort("next_date, id desc")
        .group_by(&["next_date:week", "user_id", "kind"])
        .todo("todo")
        .no_new_button()
        .not_searched()
        .empty("할 것이 없습니다. 기회마다 다음 행동과 날짜를 적으면 여기에 모입니다.")
}

fn inquiries() -> ListView {
    let list = ListView::new(MODEL, "문의")
        .named(INQUIRIES)
        .stage("crm")
        .only(field("partner_id").is_empty())
        .columns(&["name", "company_name", "contact_name"])
        .column(Column::new("phone").hide_narrow())
        .column(Column::new("email").hide_narrow())
        .columns(&["date", "state"])
        .column(Column::new("next_date").due())
        .column(Column::new("user_id").hide_narrow())
        .facet_each("state");
    with_people(list)
        .facet(Facet::new(
            "waiting",
            "손대지 않음",
            mine_to_do().and(field("next_date").is_empty()),
        ))
        .selected(&["state:open"])
        .group_by(&["user_id", "date:week", "lost_reason_id"])
        .todo("waiting")
        .bulk("take")
        .bulk("assign")
        .bulk("merge")
        .bulk("lose")
        .new_button("새 문의")
        .empty("문의가 없습니다. 전화나 메일로 온 문의를 적어 두십시오.")
}

fn with_people(list: ListView) -> ListView {
    list.facet(Facet::new("mine", "내 담당", field("user_id").eq(me())).group("who"))
        .facet(Facet::new("nobody", "담당자 없음", field("user_id").is_empty()).group("who"))
}

fn late() -> Facet {
    let is_late = field("state").eq(OPEN).and(field("next_date").lt(today()));
    Facet::new("late", "늦음", is_late).group("when")
}

fn no_next() -> Facet {
    let has_none = field("state").eq(OPEN).and(field("next_date").is_empty());
    Facet::new("no_next", "다음 행동 없음", has_none).group("when")
}

fn within_a_week(tx: &mut Tx) -> Res<Domain> {
    let today = tx.today();
    let end = today.add_days(6)?;
    Ok(field("next_date").ge(today).and(field("next_date").le(end)))
}

/// Nothing is planned, and nothing has happened for a while.
fn stalled(tx: &mut Tx) -> Res<Domain> {
    let since = tx.today().add_days(STALLED_AFTER.saturating_neg())?;
    Ok(field("state")
        .eq(OPEN)
        .and(field("next_date").is_empty())
        .and(field("active_on").le(since)))
}

fn closing(tx: &mut Tx) -> Res<Domain> {
    let end = tx.today().month_end();
    Ok(field("state")
        .eq(OPEN)
        .and(field("close_date").is_set())
        .and(field("close_date").le(end)))
}
