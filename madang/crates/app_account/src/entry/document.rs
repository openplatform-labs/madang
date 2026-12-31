//! The head of an entry.

mod checks;
mod figures;

use super::kind::{DOCUMENTS, Kind, OPTIONS};
use super::{LINE, MODEL, STATES, held, post, reset, residual, reverse, seal, size};
use crate::journal::number;
use crate::{READER, USER, journal, matching, payment, refuse, settings, term};
use app_base::{currency, partner};
use mbase::{Dec, Error, Res};
use mkernel::*;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    let model = b.model(MODEL, "전표");
    let model = head(model);
    let model = sums(model);
    let model = links(model);
    let model = rules(model);
    actions(model)
        .permit(READER, "r", Domain::All)
        .permit(USER, "crud", Domain::All)
        .restrict("crud", in_my_companies())
        .restrict(
            "d",
            field("state").ne("posted").and(field("name").is_empty()),
        )
        .done()
}

fn head(model: ModelBuilder<'_>) -> ModelBuilder<'_> {
    model
        .field(
            "kind",
            choice("종류", &OPTIONS)
                .required()
                .default("entry")
                .indexed(),
        )
        .field(
            "side",
            choice("매출과 매입", &[("sale", "매출"), ("purchase", "매입")])
                .compute(figures::side, &["kind"])
                .stored(),
        )
        .field(
            "state",
            choice("상태", &STATES)
                .required()
                .default("draft")
                .readonly()
                .no_copy()
                .tracked()
                .indexed(),
        )
        .field("name", text("번호").readonly().no_copy().indexed())
        .field("series", text("번호의 앞부분").readonly().no_copy())
        .field("number", integer("순번").readonly().no_copy())
        .field(
            "label",
            text("전표")
                .compute(figures::label, &["name", "kind", "partner_id.label"])
                .stored(),
        )
        .field(
            "invoice_date",
            date("작성일")
                .no_copy()
                .help("비워 두면 전기하는 날입니다. 환율과 기한은 이날부터 셉니다."),
        )
        .field(
            "date",
            date("전표일")
                .required()
                .no_copy()
                .indexed()
                .compute(figures::usual_date, &["invoice_date"])
                .reads(&["state"])
                .stored()
                .editable()
                .help("장부에 올라가는 날입니다."),
        )
        .field(
            "partner_id",
            many2one("거래처", partner::MODEL)
                .on_delete_restrict()
                .tracked(),
        )
        .field(
            "commercial_id",
            many2one("대표 거래처", partner::MODEL)
                .on_delete_restrict()
                .compute(figures::commercial, &["partner_id.commercial_id", "state"])
                .stored(),
        )
        .field(
            "company_id",
            many2one("회사", "res.company")
                .required()
                .default(my_company()),
        )
        .field(
            "journal_id",
            many2one("분개장", journal::MODEL)
                .required()
                .check_company()
                .limit_to(field("company_id").eq(this("company_id")))
                .compute(figures::usual_journal, &["kind", "company_id"])
                .reads(&[journal::MODEL, settings::MODEL])
                .stored()
                .editable(),
        )
        .field(
            "currency_id",
            many2one("통화", currency::MODEL)
                .required()
                .compute(
                    figures::usual_currency,
                    &["kind", "journal_id", "company_id"],
                )
                .reads(&["journal_id.currency_id", "company_id.currency_id"])
                .stored()
                .editable(),
        )
        .field(
            "company_currency_id",
            related("회사 통화", "company_id.currency_id").stored(),
        )
        .field(
            "term_id",
            many2one("결제 조건", term::MODEL)
                .on_delete_restrict()
                .compute(figures::usual_term, &["partner_id", "kind"])
                .reads(&[
                    "partner_id.commercial_id.payment_term_id",
                    "partner_id.commercial_id.vendor_term_id",
                ])
                .stored()
                .editable(),
        )
        .field(
            "due",
            date("기한")
                .no_copy()
                .compute(figures::usual_due, &["kind", "term_id", "invoice_date"])
                .reads(&["state"])
                .reads(term::READS)
                .stored()
                .editable()
                .help("나누어 내면 마지막 기한입니다."),
        )
        .field(
            "ref",
            text("거래처 문서 번호")
                .no_copy()
                .help("거래처가 보낸 청구서의 번호나 증빙의 번호입니다."),
        )
        .field(
            "has_same_ref",
            boolean("같은 문서 번호")
                .compute(figures::has_same_ref, &["ref", "kind", "commercial_id"]),
        )
        .field(
            "origin",
            text("근거 문서")
                .no_copy()
                .help("이 전표를 만든 주문이나 출고의 번호입니다."),
        )
        .field(
            "held",
            money("유보금", "currency_id")
                .no_copy()
                .help("합계 가운데 나중에 주고받기로 하고 남겨 두는 금액입니다. 준공이나 하자 기간이 끝나면 그 기한을 정합니다."),
        )
        .field("note", multiline("메모"))
        .field("rate_text", text("환율").readonly().no_copy())
        .field(
            "is_foreign",
            boolean("외화").compute(
                figures::is_foreign,
                &["currency_id", "company_id", "line_ids.currency_id"],
            ),
        )
        .field(
            "has_currencies",
            boolean("다른 통화 사용").compute(figures::has_currencies, &["is_foreign"]),
        )
        .field("is_exchange", boolean("환차 전표").readonly().no_copy())
        .field(
            "is_automatic",
            boolean("저절로 생긴 전표")
                .readonly()
                .no_copy()
                .help("다른 일을 따라 생긴 전표라서 직접 고치거나 되돌리지 않습니다."),
        )
        .field(
            "takes_back",
            boolean("되돌리면서 생긴 전표")
                .readonly()
                .no_copy()
                .help("반품이나 환불을 따라 저절로 생긴 전표입니다. 그 사이에 보관한 계정과목에도 적습니다."),
        )
        .field("seal", text("봉인").readonly().no_copy().groups(&[]))
}

fn sums(model: ModelBuilder<'_>) -> ModelBuilder<'_> {
    model
        .field("untaxed", money("공급가액", "currency_id").stored())
        .field("tax", money("세액", "currency_id").stored())
        .field("total", money("합계", "currency_id").stored().tracked())
        .compute(
            &["untaxed", "tax", "total"],
            figures::totals,
            &[
                "kind",
                "item_ids.untaxed",
                "item_ids.tax",
                "item_ids.total",
                "line_ids.debit",
            ],
        )
        .field(
            "book_total",
            money("전표 금액", "company_currency_id").stored(),
        )
        .field(
            "credit_total",
            money("대변 합계", "company_currency_id")
                .compute(figures::credit_total, &["line_ids.credit"]),
        )
        .field(
            "gap",
            money("차변과 대변의 차이", "company_currency_id").stored(),
        )
        .field(
            "book_net",
            money("공급가액(장부 통화)", "company_currency_id")
                .help("환불은 0보다 작습니다.")
                .stored(),
        )
        .compute(
            &["book_total", "gap", "book_net"],
            figures::book_sums,
            &[
                "kind",
                "line_ids.debit",
                "line_ids.credit",
                "line_ids.balance",
                "line_ids.kind",
            ],
        )
        .field("residual", money("남은 금액", "currency_id").stored())
        .field(
            "payment_state",
            choice("결제", &residual::STATES).stored().indexed(),
        )
        .field("next_due", date("다음 기한").stored().indexed())
        .field(
            "held_open",
            money("기한 없는 유보금", "currency_id")
                .stored()
                .help("남은 금액 가운데 아직 주고받을 날을 정하지 않은 유보금입니다."),
        )
        .compute_reading(
            &["residual", "payment_state", "next_due", "held_open"],
            residual::of_documents,
            &[
                "kind",
                "state",
                "line_ids.kind",
                "line_ids.due",
                "line_ids.release_on",
                "line_ids.residual",
                "line_ids.residual_currency",
                "line_ids.debit_match_ids",
                "line_ids.credit_match_ids",
            ],
            &[matching::MODEL, "kind"],
        )
        .field("signed_total", money("합계", "currency_id").stored())
        .field(
            "signed_residual",
            money("남은 금액", "currency_id").stored(),
        )
        .compute(
            &["signed_total", "signed_residual"],
            figures::signed,
            &["kind", "total", "residual"],
        )
}

fn links(model: ModelBuilder<'_>) -> ModelBuilder<'_> {
    model
        .field("item_ids", one2many("품목", LINE, "item_of").copy())
        .field("line_ids", one2many("분개", LINE, "move_id"))
        .field(
            "debit_match_ids",
            one2many("맞춘 내역", matching::MODEL, "debit_move_id"),
        )
        .field(
            "credit_match_ids",
            one2many("맞춘 내역", matching::MODEL, "credit_move_id"),
        )
        .field(
            "payment_ids",
            one2many("수금과 지급", payment::MODEL, "move_id"),
        )
        .field(
            "payment_id",
            many2one("수금·지급", payment::MODEL).compute(figures::payment_of, &["payment_ids"]),
        )
        .field(
            "reversed_id",
            many2one("원래 전표", MODEL)
                .on_delete_restrict()
                .readonly()
                .no_copy(),
        )
        .field(
            "reversal_ids",
            one2many("되돌린 전표", MODEL, "reversed_id"),
        )
}

fn rules(model: ModelBuilder<'_>) -> ModelBuilder<'_> {
    model
        .title("label")
        .order("date desc, id desc")
        .search_by(&["name", "ref", "origin", "partner_id.label"])
        .logged()
        .unique_when(
            &["name", "company_id"],
            field("name").is_set(),
            "같은 번호의 전표가 이미 있습니다.",
        )
        .constraint(
            &["series", "date", "journal_id", "kind"],
            checks::check_series,
        )
        .constraint(
            &["kind", "journal_id", "journal_id.type"],
            checks::check_journal,
        )
        .constraint(
            &["kind", "item_ids", "line_ids", "currency_id"],
            checks::check_lines,
        )
        .constraint(&["kind", "invoice_date", "due"], checks::check_due)
        .constraint(&["kind", "held", "total"], held::check)
        .on_change(&["held"], held::keep)
        .constraint(size::OF_DOCUMENTS, size::check)
        .constraint(seal::DEPENDS, seal::check)
        .on_create(checks::check_open_due)
        .on_change(&["due"], checks::check_open_due)
        .on_change(&["kind"], checks::keep_kind)
        .on_delete(reset::before_delete)
}

fn actions(model: ModelBuilder<'_>) -> ModelBuilder<'_> {
    let is_document = || field("kind").is_in(DOCUMENTS);
    let is_open = || {
        field("state")
            .eq("posted")
            .and(is_document())
            .and(field("payment_state").is_in(["not_paid", "partial"]))
    };
    // Those that follow from something else change with it.
    let is_own = || {
        field("is_exchange")
            .eq(false)
            .and(field("is_automatic").eq(false))
    };
    let is_matched = field("debit_match_ids")
        .is_set()
        .or(field("credit_match_ids").is_set());
    model
        .action(
            Action::new("post", "전기", post::post)
                .visible_when(field("state").eq("draft"))
                .groups(&[USER])
                .sudo(),
        )
        .action(
            Action::new("pay", "수금·지급", payment::pay::run)
                .visible_when(is_open())
                .groups(&[USER])
                .sudo(),
        )
        .action(
            Action::new("match", "입금·환불과 맞추기", matching::dialog::run)
                .visible_when(is_open())
                .groups(&[USER])
                .sudo(),
        )
        .action(
            Action::new("unmatch", "맞춤 풀기", matching::dialog::undo)
                .visible_when(
                    field("state")
                        .eq("posted")
                        .and(field("is_exchange").eq(false))
                        .and(is_matched),
                )
                .groups(&[USER])
                .sudo(),
        )
        .action(
            Action::new("release", "유보금 기한 정하기", held::release_action)
                .visible_when(is_open().and(field("held").gt(0)))
                .groups(&[USER])
                .sudo(),
        )
        .action(
            Action::new("reverse", "환불·역분개", reverse::reverse)
                .visible_when(field("state").eq("posted").and(is_own()))
                .groups(&[USER])
                .sudo(),
        )
        .action(
            Action::new("reset", "초안으로", reset::reset)
                .visible_when(
                    field("state")
                        .ne("draft")
                        .and(is_own())
                        .and(field("payment_ids").is_empty()),
                )
                .groups(&[USER])
                .sudo(),
        )
        .action(
            Action::new("cancel", "취소", reset::cancel)
                .visible_when(
                    field("state")
                        .eq("draft")
                        .and(field("payment_ids").is_empty()),
                )
                .groups(&[USER])
                .sudo()
                .ask("이 전표를 취소할까요? 붙은 번호는 그대로 남습니다."),
        )
}

fn is_posted(tx: &mut Tx, id: i64) -> Res<bool> {
    Ok(tx.text(MODEL, id, "state")? == "posted")
}
