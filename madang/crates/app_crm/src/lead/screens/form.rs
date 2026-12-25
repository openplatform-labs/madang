use super::{LOST, MODEL, OPEN, WON};
use mkernel::{field, today};
use mui::*;

pub(super) fn screens(s: &mut Screens) {
    let is_open = field("state").eq(OPEN);
    let is_inquiry = field("partner_id").is_empty();
    let is_unplanned = is_open.clone().and(field("next_date").is_empty());
    s.form(
        FormView::new(MODEL)
            .title("name")
            .kind("kind")
            .track_with("column_id", &[], "move")
            .amount("예상 매출", "expected_revenue")
            .facts(&["partner_id"])
            // What "행동 마치기" is about.
            .fact_when("next_action", is_open.clone())
            .fact_when("next_date", is_open.clone())
            .facts(&["close_date", "user_id", "lost_reason_id"])
            .next("convert")
            .next("take")
            .next("finish_step")
            .next("plan_step")
            .locked_when(is_open.clone().negate())
            .warning(
                Tone::Warn,
                "수주 예정일이 지났습니다. 날짜를 다시 정하십시오.",
                is_open.clone().and(field("close_date").lt(today())),
            )
            .warning(
                Tone::Info,
                "다음 행동이 없습니다. 언제 무엇을 할지 정해 두면 오늘 화면에서 알려 드립니다.",
                is_unplanned,
            )
            .step(Step::this("lead", "기회").done_when(field("state").eq(WON)))
            .section(
                Section::new("main", "기본 정보")
                    .item(
                        Item::new("name")
                            .wide()
                            .placeholder("무엇을 팔 기회입니까?"),
                    )
                    .fields(&["partner_id", "expected_revenue", "close_date"])
                    .item(Item::new("probability"))
                    .fields(&["user_id", "team_id"]),
            )
            .section(
                Section::new("next", "다음 행동")
                    .when(is_open)
                    .item(Item::new("next_action").placeholder("견적 보내기"))
                    .item(Item::new("next_date")),
            )
            .section(
                Section::new("contact", "연락처")
                    .item(Item::new("company_name").when(is_inquiry.clone()))
                    .fields(&["contact_name"])
                    .item(Item::new("phone").input(InputKind::Tel))
                    .item(Item::new("email").input(InputKind::Email)),
            )
            .section(
                Section::new("more", "그 밖")
                    .fields(&["tag_ids", "is_important", "date", "code", "company_id"])
                    .item(Item::new("lost_reason_id").when(field("state").eq(LOST)))
                    .item(Item::new("closed_on").when(field("closed_on").is_set()))
                    .item(Item::new("note").wide()),
            ),
    );
}
