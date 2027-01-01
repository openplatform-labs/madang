use super::super::{CANCELLED, CONFIRMED, DRAFT, MODEL, QUOTATION, SENT};
use super::{ORDERS, QUOTES};
use crate::STAGE;
use app_crm::OWN;
use mbase::Res;
use mkernel::{Domain, Tx, field, me, today};
use mui::*;

/// A sent quotation without an answer is worth a call after so many days.
const ANSWER_AFTER: i32 = 7;

pub(super) fn screens(s: &mut Screens) {
    s.list(quotes());
    s.list(orders());
}

fn quotes() -> ListView {
    let list = ListView::new(MODEL, "견적")
        .named(QUOTES)
        .stage(STAGE)
        .groups(&[OWN])
        .only(field("state").ne(CONFIRMED))
        .columns(&["name", "partner_id", "date"])
        .column(Column::new("valid_until").due_while(field("state").is_in(QUOTATION)))
        .column(Column::new("total").sum())
        .columns(&["state"])
        .column(Column::new("lead_id").hide_narrow())
        .column(Column::new("user_id").hide_narrow())
        .column(Column::new("tag_ids").hide_narrow())
        .facet(Facet::new("open", "진행 중", field("state").is_in(QUOTATION)).group("state"))
        .facet(Facet::new("draft", "견적 작성", field("state").eq(DRAFT)).group("state"))
        .facet(Facet::new("sent", "견적 보냄", field("state").eq(SENT)).group("state"))
        .facet(Facet::new("cancelled", "취소", field("state").eq(CANCELLED)).group("state"));
    with_people(list)
        .facet(Facet::new("late", "기한 지남", is_expired()))
        .facet(Facet::computed("answer", "답을 기다림", waits))
        .selected(&["open"])
        .sort("valid_until, id desc")
        .group_by(&["state", "user_id", "team_id", "commercial_id", "date:month"])
        .todo("answer")
        .bulk("send")
        .bulk("cancel")
        .board(
            BoardView::by("state")
                .title("partner_id")
                .second("name")
                .amount("total")
                .note(&["user_id"])
                .badges(&["valid_until", "tag_ids"])
                .folded(&[CANCELLED])
                .moves(Moves::each(&[
                    (SENT, "send"),
                    (CONFIRMED, "confirm"),
                    (CANCELLED, "cancel"),
                    (DRAFT, "reset"),
                ])),
        )
        .chart(
            ChartView::bar("user_id")
                .sum("book_untaxed")
                .series("state"),
        )
        .new_button("새 견적")
        .empty("견적이 없습니다. 첫 견적을 만드십시오.")
}

fn orders() -> ListView {
    let list = ListView::new(MODEL, "주문")
        .named(ORDERS)
        .stage(STAGE)
        .groups(&[OWN])
        .only(field("state").eq(CONFIRMED))
        .columns(&["name", "partner_id", "confirmed_on"])
        .column(Column::new("ship_date").due_while(is_shipping()))
        .column(Column::new("total").sum())
        .column(
            Column::new("to_invoice_total")
                .sum()
                .hide_zero()
                .hide_narrow(),
        )
        .columns(&["delivery_state", "invoice_state"])
        .column(Column::new("margin").sum().hide_narrow())
        .column(Column::new("user_id").hide_narrow())
        .facet(Facet::new("active", "진행 중", is_active()))
        .selected(&["active"])
        .facet(Facet::new("due", "청구할 것", field("invoice_state").eq("due")).group("invoice"))
        .facet(
            Facet::new(
                "claims",
                "기성으로 청구",
                field("invoice_state").eq("claims"),
            )
            .group("invoice"),
        )
        .facet(
            Facet::new("refund", "환불할 것", field("invoice_state").eq("refund")).group("invoice"),
        )
        .facet(
            Facet::new("invoiced", "청구 완료", field("invoice_state").eq("done")).group("invoice"),
        )
        .facet(Facet::new("shipping", "보낼 것", is_shipping()).group("delivery"))
        .facet(
            Facet::new("missing", "출고 계획 없음", field("has_missing").eq(true))
                .group("delivery"),
        );
    with_people(list)
        .facet(Facet::computed("month", "이번 달", this_month))
        .facet(Facet::new(
            "deposit",
            "선급금 남음",
            field("deposit_open").gt(0),
        ))
        .sort("confirmed_on desc, id desc")
        .group_by(&[
            "invoice_state",
            "delivery_state",
            "user_id",
            "team_id",
            "commercial_id",
            "confirmed_on:month",
        ])
        .todo("due")
        .bulk("invoice")
        .bulk("lock")
        .board(
            BoardView::by("invoice_state")
                .title("partner_id")
                .second("name")
                .amount("total")
                .note(&["confirmed_on", "user_id"])
                .badges(&["delivery_state", "tag_ids"]),
        )
        .chart(
            ChartView::bar("confirmed_on:month")
                .sum("book_untaxed")
                .series("user_id")
                .stacked(),
        )
        .no_new_button()
        .empty("주문이 없습니다. 견적을 확정하면 여기에 모입니다.")
}

fn with_people(list: ListView) -> ListView {
    list.facet(Facet::new("mine", "내 담당", field("user_id").eq(me())).group("who"))
        .facet(Facet::new("nobody", "담당자 없음", field("user_id").is_empty()).group("who"))
}

/// Something is still to be delivered or invoiced.
fn is_active() -> Domain {
    let is_billed = field("invoice_state").eq("done");
    is_shipping().or(is_billed.negate())
}

fn is_shipping() -> Domain {
    field("delivery_state").is_in(["waiting", "partial"])
}

fn is_expired() -> Domain {
    field("state")
        .is_in(QUOTATION)
        .and(field("valid_until").lt(today()))
}

/// Quotations that were sent a while ago or are about to expire.
pub(crate) fn waits(tx: &mut Tx) -> Res<Domain> {
    let long_ago = tx.today().add_days(ANSWER_AFTER.saturating_neg())?;
    let soon = tx.today().add_days(3)?;
    let ends = field("valid_until")
        .is_set()
        .and(field("valid_until").le(soon));
    Ok(field("state")
        .eq(SENT)
        .and(field("date").le(long_ago).or(ends)))
}

fn this_month(tx: &mut Tx) -> Res<Domain> {
    Ok(field("confirmed_on").ge(tx.today().month_start()))
}
