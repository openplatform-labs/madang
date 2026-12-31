//! Orders. One begins as a request for prices, may need approval, and once it is confirmed the goods are expected.

mod figures;
pub(crate) mod guards;
pub mod steps;

use crate::{MANAGER, USER, line};
use app_account::{READER, settings, tax, term};
use app_base::{company, currency, partner, vendor};
use app_stock::warehouse;
use mbase::Res;
use mkernel::*;

pub const MODEL: &str = "purchase.order";

pub(crate) const STATES: [(&str, &str); 5] = [
    ("draft", "작성 중"),
    ("sent", "견적 요청함"),
    ("to_approve", "승인 대기"),
    ("confirmed", "발주함"),
    ("cancelled", "취소"),
];

const RECEIPTS: [(&str, &str); 3] = [
    ("pending", "입고 대기"),
    ("partial", "일부 입고"),
    ("full", "입고 완료"),
];

const INVOICES: [(&str, &str); 3] = [
    ("to_bill", "청구서 대기"),
    ("refund", "환불 대기"),
    ("billed", "청구 완료"),
];

/// What can still be changed freely.
pub(crate) const EDITABLE: [&str; 2] = ["draft", "sent"];
const NOT_CONFIRMED: [&str; 3] = ["draft", "sent", "to_approve"];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.sequence(Sequence::new(MODEL, "발주", "PO{yy}{month}-"));
    let model = b.model(MODEL, "발주");
    let model = terms(model);
    let model = sums(model);
    actions(rules(model)).done()
}

/// What we agree on with the vendor.
fn terms(model: ModelBuilder<'_>) -> ModelBuilder<'_> {
    model
        .field("name", text("번호").readonly().no_copy().numbered(MODEL))
        .field(
            "partner_id",
            many2one("공급처", partner::MODEL)
                .required()
                .tracked()
                .on_delete_restrict()
                .limit_to(field("parent_id").is_empty()),
        )
        .field(
            "vendor_ref",
            text("공급처 문서 번호")
                .no_copy()
                .help("공급처가 보낸 견적서나 주문 확인서의 번호입니다."),
        )
        .field("date", date("요청일").required().default(today()).no_copy())
        .field(
            "ordered_date",
            date("발주일").readonly().no_copy().tracked().indexed(),
        )
        // The same day once more, written by nothing but the order itself.
        .field(
            "agreed_on",
            date("발주한 날").readonly().no_copy().groups(&[]),
        )
        .field(
            "due",
            date("납기")
                .no_copy()
                .tracked()
                .help("비워 두면 공급처 가격에 적힌 납기로 셉니다."),
        )
        .field(
            "expected",
            date("입고 예정일")
                .compute(
                    figures::expected,
                    &["due", "date", "ordered_date", "line_ids.delay_days"],
                )
                .stored(),
        )
        .field(
            "awaited",
            date("입고 예정일")
                .compute(figures::awaited, &["expected", "state", "receipt_state"])
                .stored()
                .help("아직 받을 것이 있는 발주의 입고 예정일입니다."),
        )
        .field(
            "company_id",
            many2one("회사", company::MODEL)
                .required()
                .default(my_company()),
        )
        .field(
            "warehouse_id",
            many2one("받을 창고", warehouse::MODEL)
                .required()
                .check_company()
                .on_delete_restrict()
                .default_with(warehouse::default_warehouse),
        )
        .field(
            "currency_id",
            many2one("통화", currency::MODEL)
                .required()
                .on_delete_restrict()
                .compute(figures::usual_currency, &["partner_id", "company_id"])
                .reads(&["partner_id.purchase_currency_id"])
                .reads(vendor::READS)
                .stored()
                .editable(),
        )
        .field(
            "company_currency_id",
            related("회사 통화", "company_id.currency_id").stored(),
        )
        .field(
            "is_foreign",
            boolean("외화 발주")
                .compute(figures::is_foreign, &["currency_id", "company_currency_id"]),
        )
        .field(
            "rate",
            decimal("적용 환율")
                .compute(
                    figures::rate,
                    &["currency_id", "company_id", "date", "ordered_date"],
                )
                .reads(&["state"])
                .reads(currency::READS)
                .stored()
                .help("외화 하나가 회사 통화로 얼마인지입니다. 발주하는 날의 환율로 정해집니다."),
        )
        .field(
            "term_id",
            many2one("지급 조건", term::MODEL)
                .on_delete_restrict()
                .compute(figures::usual_term, &["partner_id"])
                .reads(&["partner_id.vendor_term_id"])
                .stored()
                .editable(),
        )
        .field(
            "user_id",
            many2one("담당자", "res.users").default(me()).tracked(),
        )
        .field(
            "origin",
            text("근거")
                .no_copy()
                .help("보충 제안처럼 이 발주를 만든 일입니다."),
        )
        .field("note", multiline("전달 사항"))
        .field(
            "state",
            choice("상태", &STATES)
                .default("draft")
                .readonly()
                .no_copy()
                .tracked()
                .indexed(),
        )
}

fn sums(model: ModelBuilder<'_>) -> ModelBuilder<'_> {
    model
        .field("untaxed", money("공급가액", "currency_id").stored())
        .field("tax", money("세액", "currency_id").stored())
        .field("total", money("합계", "currency_id").stored().tracked())
        .compute(
            &["untaxed", "tax", "total"],
            figures::sums,
            &["line_ids.untaxed", "line_ids.tax", "line_ids.total"],
        )
        .field(
            "book_total",
            money("합계(회사 통화)", "company_currency_id").stored(),
        )
        .field(
            "book_untaxed",
            money("공급가액(회사 통화)", "company_currency_id").stored(),
        )
        .compute(
            &["book_total", "book_untaxed"],
            figures::in_books,
            &["total", "untaxed", "rate"],
        )
        .field(
            "approved_total",
            money("승인한 금액", "company_currency_id")
                .readonly()
                .no_copy(),
        )
        .field(
            "summary",
            text("내용").compute(figures::summary, &["line_ids.product_id.full_name"]),
        )
        .field(
            "brief",
            text("공급처와 내용").compute(figures::brief, &["partner_id.label", "summary"]),
        )
}

fn rules(model: ModelBuilder<'_>) -> ModelBuilder<'_> {
    model
        .order("date desc, id desc")
        .search_by(&["name", "partner_id.label", "vendor_ref", "origin"])
        .logged()
        .constraint(&["date", "due"], guards::check_due)
        .on_change(
            &["partner_id", "company_id", "warehouse_id", "currency_id"],
            guards::keep_terms,
        )
        .on_change(&["date"], guards::keep_date)
        .constraint(&["ordered_date", "agreed_on"], guards::check_agreed)
        .constraint(guards::SUMS, guards::check_size)
        .on_change(&["due"], guards::follow_due)
        .on_delete(guards::keep_confirmed)
        .permit(USER, "cru", Domain::All)
        .permit(USER, "d", field("state").ne("confirmed"))
        // Who pays a bill sees what was ordered.
        .permit(READER, "r", Domain::All)
        .restrict("crud", in_my_companies())
}

fn actions(model: ModelBuilder<'_>) -> ModelBuilder<'_> {
    let is_confirmed = || field("state").eq("confirmed");
    model
        .action(
            Action::new("send", "요청함으로 표시", steps::send_action)
                .visible_when(field("state").eq("draft"))
                .groups(&[USER]),
        )
        .action(
            Action::new("confirm", "발주", steps::confirm_action)
                .visible_when(field("state").is_in(EDITABLE))
                .groups(&[USER]),
        )
        .action(
            Action::new("approve", "승인", steps::approve_action)
                .visible_when(field("state").eq("to_approve"))
                .groups(&[MANAGER]),
        )
        .action(
            Action::new("reject", "반려", steps::reject_action)
                .visible_when(field("state").eq("to_approve"))
                .groups(&[MANAGER]),
        )
        .action(
            Action::new("receive", "입고 보기", steps::receive_action)
                .visible_when(
                    is_confirmed().and(field("receipt_state").is_in(["pending", "partial"])),
                )
                .groups(&[USER])
                .read_only(),
        )
        .action(
            Action::new("bill", "청구서 적기", crate::bill::bill_action)
                .visible_when(
                    is_confirmed()
                        .and(is_owed().or(field("receipt_state").is_in(["pending", "partial"]))),
                )
                .groups(&[USER]),
        )
        .action(
            Action::new("stop", "남은 입고 취소", steps::stop_action)
                .visible_when(is_confirmed().and(field("receipt_state").eq("partial")))
                .groups(&[USER])
                .ask("아직 받지 않은 물건은 받지 않을까요? 받은 물건은 그대로 남습니다."),
        )
        .action(
            Action::new("cancel", "취소", steps::cancel_action)
                .visible_when(
                    field("state")
                        .ne("cancelled")
                        .and(field("line_ids.received").gt(0).negate()),
                )
                .groups(&[USER])
                .ask("이 발주를 취소할까요? 예정된 입고가 있으면 함께 취소됩니다."),
        )
        .action(
            Action::new("reopen", "다시 작성", steps::reopen_action)
                .visible_when(field("state").eq("cancelled"))
                .groups(&[USER]),
        )
}

/// What comes from the lines, the receipts and the bills, once those are declared.
pub(crate) fn register_progress(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .field(
            "receipt_state",
            choice("입고", &RECEIPTS)
                .compute(
                    figures::receipt_state,
                    &["state", "transfer_ids.state", "transfer_ids.return_of_id"],
                )
                .stored(),
        )
        .field("to_bill", money("청구받을 금액", "currency_id").stored())
        .field("invoice_state", choice("청구", &INVOICES).stored())
        .compute_reading(
            &["to_bill"],
            figures::to_bill,
            line::TO_BILL,
            &[currency::MODEL, settings::MODEL, tax::MODEL],
        )
        .compute(
            &["invoice_state"],
            figures::invoice_state,
            &[
                "to_bill",
                "receipt_state",
                "line_ids.kind",
                "line_ids.owed",
                "line_ids.billed",
                "line_ids.open_amount",
                "line_ids.billed_amount",
            ],
        )
        .done()
}

/// Orders that were given and of which something is still to come: goods, or the bill.
pub(crate) fn is_open() -> Domain {
    field("state").eq("confirmed").and(
        field("receipt_state")
            .is_in(["pending", "partial"])
            .or(is_owed()),
    )
}

/// The vendor has a bill to send, or a refund for what went back.
pub(crate) fn is_owed() -> Domain {
    waits_for_bill().or(waits_for_refund())
}

pub(crate) fn waits_for_bill() -> Domain {
    field("invoice_state").eq("to_bill")
}

pub(crate) fn waits_for_refund() -> Domain {
    field("invoice_state").eq("refund")
}

/// Orders whose goods should have been here before today.
pub(crate) fn is_late() -> Domain {
    field("state")
        .eq("confirmed")
        .and(field("receipt_state").is_in(["pending", "partial"]))
        .and(field("expected").lt(today()))
}

pub(crate) fn is_confirmed(tx: &mut Tx, id: i64) -> Res<bool> {
    Ok(tx.text(MODEL, id, "state")? == "confirmed")
}

pub(crate) fn lines_of(tx: &mut Tx, id: i64) -> Res<Vec<i64>> {
    let mut found = Vec::new();
    for own in tx.links(MODEL, id, "line_ids")? {
        if tx.text(line::MODEL, own, "kind")? == "item" {
            found.push(own);
        }
    }
    Ok(found)
}
