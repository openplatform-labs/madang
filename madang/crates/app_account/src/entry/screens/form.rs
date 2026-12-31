use crate::account::{PAYABLE, RECEIVABLE};
use crate::entry::kind::{DOCUMENTS, PURCHASE};
use crate::entry::{LINE, MODEL};
use mkernel::field;
use mui::*;

/// Sections that others can change: `main`, `more`; tables: `item_ids`, `line_ids`, `debit_match_ids`,
/// `credit_match_ids`.
pub(super) fn entry(s: &mut Screens) {
    let is_document = field("kind").is_in(DOCUMENTS);
    let is_invoice = field("kind").is_in(["sale_invoice", "purchase_bill"]);
    let is_draft = field("state").eq("draft");
    let is_open = field("payment_state").is_in(["not_paid", "partial"]);
    let is_entry = field("kind").eq("entry");
    let is_posted = field("state").eq("posted");
    let from_payment = field("payment_ids").is_set();
    let counts = || field("state").ne("cancelled");
    // A refund from an order takes back items, maybe of several invoices, and no invoice as a whole.
    let is_reversed = field("reversal_ids")
        .any(counts())
        .or(field("item_ids").any(field("refund_item_ids").any(counts())));
    let is_matched = field("debit_match_ids")
        .is_set()
        .or(field("credit_match_ids").is_set());
    let has_no_lines = is_document
        .clone()
        .and(field("item_ids").is_empty())
        .or(is_entry.clone().and(field("line_ids").is_empty()));
    let owes = field("line_ids").any(
        field("account_type")
            .is_in([RECEIVABLE, PAYABLE])
            .and(field("partner_id").is_set()),
    );
    // It took back a payment, and only a new payment can undo that.
    let gives_back = field("reversed_id.payment_ids").is_set();
    // An entry by hand may need another currency.
    let is_foreign = field("is_foreign").eq(true).or(field("kind")
        .eq("entry")
        .and(is_draft.clone())
        .and(field("has_currencies").eq(true)));
    let foreign = |path: &str| {
        let is_one = field("is_foreign").eq(true);
        LineField::new(path)
            .when(is_foreign.clone())
            .when_read(is_one)
    };
    let has_partner = is_document.clone().and(field("partner_id").is_set());
    s.form(
        FormView::new(MODEL)
            .kind("kind")
            .track("state", &["cancelled"])
            .amount("합계", "total")
            .facts(&["partner_id", "date", "next_due", "payment_state"])
            .fact_when("held_open", field("held_open").gt(0))
            .fact_when("payment_id", from_payment.clone())
            .fact_when("reversed_id", field("reversed_id").is_set())
            .edit_first_when(is_draft.clone().and(has_no_lines))
            .next("post")
            .next_when("pay", is_open)
            .hide_when("reverse", field("kind").is_in(["sale_refund", "purchase_refund"]))
            .hide_when("reverse", is_entry.clone().and(is_reversed.clone()))
            .hide_when("reverse", gives_back.clone())
            .hide_when("reset", gives_back)
            .hide_when("reset", is_reversed.clone())
            .hide_when("reset", is_matched)
            .warning(
                Tone::Warn,
                "같은 거래처의 같은 문서 번호가 이미 있습니다. 두 번 적은 것이 아닌지 확인해 주십시오.",
                // Several invoices of ours for one order of the customer are nothing special.
                field("has_same_ref")
                    .eq(true)
                    .and(is_draft.clone())
                    .and(field("kind").is_in(PURCHASE)),
            )
            .warning(
                Tone::Warn,
                "차변과 대변의 합이 다릅니다. 같아야 전기할 수 있습니다.",
                field("gap").ne(0).and(is_draft.clone()),
            )
            // What takes back another entry, or belongs to a payment, has to be an entry.
            .warning(
                Tone::Info,
                "받을 돈과 줄 돈은 송장이나 청구서로 적는 편이 좋습니다. 그래야 기한이 있고, 기한이 지나면 오늘 화면에 나옵니다.",
                is_entry
                    .clone()
                    .and(is_draft)
                    .and(owes)
                    .and(field("reversed_id").is_empty())
                    .and(field("payment_ids").is_empty()),
            )
            .warning(
                Tone::Info,
                "환불이 있어 초안으로 되돌릴 수 없습니다. 고치려면 환불의 맞춤을 풀고, 환불을 초안으로 되돌려 취소하십시오.",
                is_document
                    .clone()
                    .and(is_posted.clone())
                    .and(is_reversed),
            )
            .warning(
                Tone::Info,
                "수금·지급에서 생긴 전표입니다. 고치려면 위의 수금·지급을 여십시오.",
                from_payment,
            )
            .warning(
                Tone::Info,
                "외화를 맞추면서 생긴 환차 전표입니다. 그 맞춤을 풀면 함께 되돌립니다.",
                field("is_exchange").eq(true),
            )
            .warning(
                Tone::Info,
                "다른 문서를 처리하면서 자동으로 생긴 전표입니다. 고치려면 그 문서에서 하십시오.",
                field("is_automatic").eq(true),
            )
            .locked_when(field("state").ne("draft"))
            .section(
                Section::new("main", "전표 정보")
                    .item(Item::new("kind").once().when(is_entry.clone()))
                    .item(Item::new("partner_id").required_when(is_document.clone()))
                    .item(Item::new("invoice_date").when(is_document.clone()))
                    .item(Item::new("date"))
                    .item(Item::new("term_id").when(is_document.clone()))
                    .item(
                        Item::new("due")
                            .when(is_document.clone())
                            .readonly_when(field("term_id").is_set()),
                    )
                    .item(Item::new("ref"))
                    .item(Item::new("journal_id").internal())
                    .item(Item::new("currency_id").when(is_document.clone()))
                    // Who gets the paper, and for the accountant what the tax invoice asks for.
                    .item(
                        Item::new("partner_id.commercial_id.business_number")
                            .label("사업자등록번호")
                            .when(has_partner.clone()),
                    )
                    .item(
                        Item::new("partner_id.address")
                            .label("주소")
                            .wide()
                            .when(has_partner),
                    ),
            )
            .lines(
                Lines::new("item_ids", "품목")
                    .when(is_document.clone())
                    .column(LineField::new("product_id").wide())
                    .columns(&["name"])
                    .column(LineField::new("account_id").internal())
                    .column(LineField::new("quantity").narrow())
                    .columns(&["unit_id", "unit_price"])
                    .column(LineField::new("discount").narrow().hide_zero())
                    .columns(&["tax_ids", "untaxed"])
                    .sections("kind", "name")
                    .sequence("sequence")
                    .empty("품목이 없습니다. 상품을 고르거나 내용을 적어 줄을 더하십시오."),
            )
            .totals(
                Totals::new()
                    .when(is_document.clone())
                    .row("공급가액", "untaxed")
                    .row("세액", "tax")
                    .total("합계", "total")
                    .due_when("남은 금액", "residual", is_posted.clone()),
            )
            .lines(
                Lines::new("line_ids", "분개")
                    .internal_when(is_document.clone())
                    .when(
                        is_entry.clone().or(is_posted),
                    )
                    .column(LineField::new("account_id").wide())
                    .column(LineField::new("partner_id"))
                    .column(LineField::new("name").wide().when(is_entry.clone()))
                    .column(LineField::new("what").wide().when(is_entry.clone().negate()))
                    .column(LineField::new("debit").hide_zero())
                    .column(LineField::new("credit").hide_zero())
                    .column(foreign("currency_id"))
                    .column(foreign("amount_currency"))
                    .columns(&["due"])
                    .column(LineField::new("release_on").when(field("held").gt(0)))
                    .sequence("sequence")
                    .empty("분개가 없습니다. 차변과 대변의 줄을 더하십시오."),
            )
            .totals(
                Totals::named("balance")
                    .when(is_entry.clone())
                    .row("차변 합계", "book_total")
                    .row("대변 합계", "credit_total")
                    .due_when("차이", "gap", field("gap").ne(0)),
            )
            .lines(
                Lines::new("debit_match_ids", "맞춘 내역")
                    .internal()
                    .when(field("debit_match_ids").is_set())
                    .columns(&["date"])
                    .column(LineField::new("credit_move_id").linked())
                    .columns(&["amount_currency"])
                    .column(LineField::new("amount").when(is_foreign.clone()))
                    .column(LineField::new("exchange_move_id").linked().when(is_foreign.clone()))
                    .readonly(),
            )
            .lines(
                Lines::new("credit_match_ids", "맞춘 내역")
                    .internal()
                    .when(field("credit_match_ids").is_set())
                    .columns(&["date"])
                    .column(LineField::new("debit_move_id").linked())
                    .columns(&["amount_currency"])
                    .column(LineField::new("amount").when(is_foreign.clone()))
                    .column(LineField::new("exchange_move_id").linked().when(is_foreign))
                    .readonly(),
            )
            .section(
                Section::new("more", "그 밖")
                    .internal()
                    .item(Item::new("origin"))
                    .item(Item::new("held").when(is_invoice.clone()))
                    .item(Item::new("rate_text").when(field("rate_text").is_set()))
                    .item(Item::new("company_id"))
                    .item(Item::new("note").wide()),
            ),
    );
    s.button(MODEL, "post", Button::new().icon(Icon::Check));
}

pub(super) fn line(s: &mut Screens) {
    s.form(
        FormView::new(LINE)
            .no_create()
            .no_copy()
            .no_delete()
            .facts(&["account_id", "partner_id", "date"])
            .locked_when(field("id").is_set())
            .section(Section::new("main", "거래").fields(&[
                "move_id",
                "account_id",
                "partner_id",
                "date",
                "what",
                "due",
                "release_on",
                "debit",
                "credit",
                "residual",
                "currency_id",
                "amount_currency",
                "residual_currency",
            ])),
    );
}
