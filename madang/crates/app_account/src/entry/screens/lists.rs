use crate::entry::kind::{PURCHASE, SALE};
use crate::entry::{LINE, MODEL};
use crate::{READER, STAGE};
use mbase::Res;
use mkernel::*;
use mui::*;

/// Not paid yet. Money goes the other way for a refund, and nobody waits for it on a certain day.
fn waiting() -> Domain {
    field("payment_state")
        .is_in(["not_paid", "partial"])
        .and(field("kind").is_in(["sale_invoice", "purchase_bill"]))
}

fn overdue(tx: &mut Tx) -> Res<Domain> {
    Ok(waiting().and(field("next_due").lt(tx.today())))
}

/// Due within a week, or already late.
fn soon(tx: &mut Tx) -> Res<Domain> {
    let until = tx.today().add_days(6)?;
    Ok(waiting().and(field("next_due").le(until)))
}

fn documents(key: &str, title: &str) -> ListView {
    let open = field("payment_state").is_in(["not_paid", "partial"]);
    let is_draft = field("state").eq("draft");
    ListView::new(MODEL, title)
        .named(key)
        .stage(STAGE)
        .groups(&[READER])
        .columns(&["name"])
        .columns(&["partner_id", "invoice_date"])
        .column(Column::new("next_due").label("기한").due())
        .column(Column::new("state"))
        .column(Column::new("payment_state").hide_narrow())
        .column(Column::new("signed_total").sum())
        .column(Column::new("signed_residual").sum().hide_zero())
        .column(Column::new("ref").hide_narrow())
        .facet(Facet::new("active", "할 것", is_draft.or(open.clone())))
        .selected(&["active"])
        .facet_each("state")
        .facet(Facet::new("open", "미결", open).group("payment"))
        .facet(Facet::computed("overdue", "기한 지남", overdue).group("payment"))
        .facet(Facet::computed("soon", "7일 안에 기한", soon).group("payment"))
        .facet(Facet::new("paid", "완결", field("payment_state").eq("paid")).group("payment"))
        .group_by(&["partner_id", "invoice_date:month", "state", "payment_state"])
        .bulk("post")
        .bulk("pay")
        .chart(ChartView::bar("date:month").sum("book_net"))
}

pub(super) fn sale(s: &mut Screens) {
    s.list(
        documents("account.sale", "매출 송장")
            .only(field("kind").is_in(SALE))
            .facet(Facet::new(
                "refund",
                "환불",
                field("kind").eq("sale_refund"),
            ))
            .todo("overdue")
            .defaults(vals! { "kind" => "sale_invoice" })
            .new_button("새 매출 송장")
            .empty("매출 송장이 없습니다. 주문을 청구하거나 새 송장을 만드십시오."),
    );
}

pub(super) fn purchase(s: &mut Screens) {
    s.list(
        documents("account.purchase", "매입 청구서")
            .only(field("kind").is_in(PURCHASE))
            .facet(Facet::new(
                "refund",
                "환불",
                field("kind").eq("purchase_refund"),
            ))
            .todo("overdue")
            .defaults(vals! { "kind" => "purchase_bill" })
            .new_button("새 매입 청구서")
            .empty("매입 청구서가 없습니다. 거래처가 보낸 청구서를 적으십시오."),
    );
}

pub(super) fn all(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "전표")
            .stage(STAGE)
            .groups(&[READER])
            .columns(&["date", "name", "kind", "partner_id"])
            .column(Column::new("ref").hide_narrow())
            .column(Column::new("origin").hide_narrow())
            .columns(&["state"])
            .column(Column::new("book_total").sum().hide_zero())
            .facet_each("state")
            .facet_each("kind")
            .group_by(&["journal_id", "date:month", "partner_id", "state"])
            .bulk("post")
            .new_button("새 전표")
            .empty("전표가 없습니다."),
    );
}

pub(super) fn lines(s: &mut Screens) {
    let owes = field("account_type").is_in(["receivable", "payable"]);
    s.list(
        ListView::new(LINE, "거래 내역")
            .stage(STAGE)
            .groups(&[READER])
            .only(
                field("state")
                    .eq("posted")
                    .and(field("kind").not_in(["section", "note"])),
            )
            .columns(&["date", "number", "account_id", "partner_id"])
            .column(Column::new("what").hide_narrow())
            .column(Column::new("debit").sum().hide_zero())
            .column(Column::new("credit").sum().hide_zero())
            .column(Column::new("residual").sum().hide_zero().hide_narrow())
            .facet(Facet::new(
                "open",
                "미결",
                field("is_open").eq(true).and(owes),
            ))
            .facet(
                Facet::new(
                    "receivable",
                    "매출채권",
                    field("account_type").eq("receivable"),
                )
                .group("account"),
            )
            .facet(
                Facet::new("payable", "매입채무", field("account_type").eq("payable"))
                    .group("account"),
            )
            .facet(
                Facet::new("cash", "현금과 예금", field("account_type").eq("cash"))
                    .group("account"),
            )
            .group_by(&["account_id", "partner_id", "journal_id", "date:month"])
            .sort("date desc, id desc")
            .opens("move_id")
            .no_new_button()
            .not_searched()
            .empty("전기한 거래가 없습니다."),
    );
}
