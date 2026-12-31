//! Lines of the ledger. An item of an invoice is one too: it has a price and taxes from the start, and debit or credit
//! once the invoice is posted.

mod books;
mod items;
mod price;

pub(crate) use books::sides;

use super::kind::Kind;
use super::{LINE, MODEL, amounts, residual, size};
use crate::category::{self, Purpose};
use crate::{READER, USER, account, journal, matching, settings, tax};
use app_base::{currency, partner, pricelist, product, unit, vendor};
use mbase::{Date, Dec, Res};
use mkernel::*;

/// The first three are written by people, the others by posting.
const KINDS: [(&str, &str); 5] = [
    ("item", "품목"),
    ("section", "제목"),
    ("note", "메모"),
    ("tax", "세금"),
    ("due", "결제할 금액"),
];

pub(super) fn register(b: &mut Builder) -> Res<()> {
    let model = b.model(LINE, "전표 줄");
    let model = item(model);
    let model = ledger(model);
    let model = open(model);
    model
        .title("label")
        .order("sequence, id")
        .search_by(&["name", "number", "partner_id.label"])
        .constraint(size::OF_ITEMS, size::check_lines)
        .onchange(&["account_id"], books::propose_rest)
        .onchange(&["debit"], books::debit_typed)
        .onchange(&["credit"], books::credit_typed)
        .onchange(&["amount_currency"], books::convert_typed)
        .permit(READER, "r", field("move_id").allows(Access::Read))
        .permit(USER, "crud", field("move_id").allows(Access::Read))
        .done()
}

/// What an invoice says.
fn item(model: ModelBuilder<'_>) -> ModelBuilder<'_> {
    model
        .field(
            "item_of",
            many2one("송장", MODEL).on_delete_cascade().no_copy(),
        )
        .field(
            "mirror_of_id",
            many2one("되돌리는 줄", LINE)
                .readonly()
                .no_copy()
                .help("전표를 되돌린 전표의 줄이 어느 줄을 되돌리는지입니다. 송장의 환불에는 '환불하는 품목'이 있습니다."),
        )
        .field(
            "refund_of",
            many2one("환불하는 품목", LINE)
                .readonly()
                .no_copy()
                .help("환불의 품목이 되돌리는 원래 송장의 품목입니다."),
        )
        .field(
            "refund_item_ids",
            one2many("환불한 품목", LINE, "refund_of"),
        )
        .field("sequence", integer("순서").default(10))
        .field("kind", choice("종류", &KINDS).required().default("item"))
        .field(
            "product_id",
            many2one("상품", product::MODEL).on_delete_restrict(),
        )
        .field(
            "name",
            text("내용")
                .compute(items::usual_name, &["product_id"])
                .stored()
                .editable(),
        )
        .field(
            "what",
            text("내용").compute(items::what, &["product_id.full_name", "name"]),
        )
        .field("quantity", decimal("수량").digits(4).default(1))
        .field(
            "unit_id",
            many2one("단위", unit::MODEL)
                .on_delete_restrict()
                .limit_to(unit::like("product_id.unit_id"))
                .compute(items::usual_unit, &["product_id"])
                .reads(&["product_id.unit_id"])
                .stored()
                .editable(),
        )
        .field(
            "unit_price",
            decimal("단가")
                .digits(4)
                .compute(price::usual_price, &["product_id", "unit_id"])
                .reads(&[
                    "quantity",
                    "item_of.kind",
                    "item_of.partner_id",
                    "item_of.currency_id",
                    "item_of.invoice_date",
                    "item_of.company_id",
                ])
                .reads(pricelist::READS)
                .reads(vendor::READS)
                .stored()
                .editable(),
        )
        .field("discount", decimal("할인(%)").digits(2))
        .field(
            "tax_ids",
            many2many("세금", tax::MODEL)
                .copy()
                .limit_to(tax::usable_by("item_of"))
                .compute(
                    items::usual_taxes,
                    &[
                        "product_id",
                        "item_of.kind",
                        "item_of.partner_id",
                        "item_of.commercial_id",
                        "kind",
                    ],
                )
                .reads(&["item_of.company_id"])
                .reads(tax::READS)
                .stored()
                .editable(),
        )
        .field("untaxed", money("공급가액", "currency_id").stored())
        .field("tax", money("세액", "currency_id").stored())
        .field("total", money("합계", "currency_id").stored())
        .compute_reading(
            &["untaxed", "tax", "total"],
            amounts::of_items,
            amounts::DEPENDS,
            amounts::READS,
        )
}

/// What the ledger says.
fn ledger(model: ModelBuilder<'_>) -> ModelBuilder<'_> {
    model
        .field(
            "move_id",
            many2one("전표", MODEL)
                .required()
                .on_delete_cascade()
                .no_copy()
                .compute(items::entry_of_item, &["item_of"])
                .stored()
                .editable(),
        )
        .field(
            "account_id",
            many2one("계정과목", account::MODEL)
                .on_delete_restrict()
                .check_company()
                .compute(
                    items::usual_account,
                    &["product_id", "item_of.kind", "kind"],
                )
                .reads(&["item_of.journal_id", "item_of.company_id"])
                .reads(&[journal::MODEL, settings::MODEL])
                .reads(category::READS)
                .stored()
                .editable(),
        )
        .field(
            "partner_id",
            many2one("거래처", partner::MODEL)
                .on_delete_restrict()
                .limit_to(field("parent_id").is_empty())
                .compute(items::partner_of_item, &["item_of.commercial_id"])
                .stored()
                .editable(),
        )
        .field("debit", money("차변", "company_currency_id").no_copy())
        .field("credit", money("대변", "company_currency_id").no_copy())
        .field(
            "balance",
            money("차변 − 대변", "company_currency_id")
                .compute(books::balance, &["debit", "credit"])
                .stored(),
        )
        .field(
            "currency_id",
            many2one("통화", currency::MODEL)
                .on_delete_restrict()
                .compute(
                    books::usual_currency,
                    &["item_of.currency_id", "account_id", "move_id"],
                )
                .reads(&["account_id.currency_id", "move_id.company_currency_id"])
                .stored()
                .editable(),
        )
        .field(
            "amount_currency",
            money("외화 금액", "currency_id")
                .no_copy()
                .compute(books::own_amount, &["debit", "credit", "currency_id"])
                .reads(&["company_currency_id"])
                .stored()
                .editable()
                .help("줄의 통화로 적은 금액입니다. 대변이면 0보다 작습니다."),
        )
        .field(
            "due",
            date("기한").no_copy().help("돈을 주고받을 날입니다."),
        )
        // Not sealed: only later somebody knows it.
        .field(
            "release_on",
            date("유보금 기한")
                .readonly()
                .no_copy()
                .help("송장에서 남겨 둔 유보금을 주고받기로 한 날입니다. 비어 있으면 아직 정하지 않았습니다."),
        )
        .field(
            "tax_id",
            many2one("세금", tax::MODEL)
                .on_delete_restrict()
                .readonly()
                .no_copy(),
        )
        .field(
            "tax_base",
            money("과세표준", "company_currency_id")
                .readonly()
                .no_copy()
                .help("세금 줄에만 있습니다. 부호는 차변이 양수입니다."),
        )
        .field("number", related("전표 번호", "move_id.name").stored())
        .field("date", related("전표일", "move_id.date").stored().indexed())
        .field("state", related("상태", "move_id.state").stored().indexed())
        .field("move_kind", related("전표 종류", "move_id.kind").stored())
        .field(
            "journal_id",
            related("분개장", "move_id.journal_id").stored(),
        )
        .field("company_id", related("회사", "move_id.company_id").stored())
        .field(
            "company_currency_id",
            related("회사 통화", "move_id.company_currency_id").stored(),
        )
        .field(
            "account_type",
            related("계정 유형", "account_id.type").stored().indexed(),
        )
        .field(
            "label",
            text("줄")
                .compute(books::label, &["number", "what", "account_id.label"])
                .stored(),
        )
}

/// What is still open of it.
fn open(model: ModelBuilder<'_>) -> ModelBuilder<'_> {
    model
        .field(
            "debit_match_ids",
            one2many("맞춘 대변", matching::MODEL, "debit_line_id"),
        )
        .field(
            "credit_match_ids",
            one2many("맞춘 차변", matching::MODEL, "credit_line_id"),
        )
        .field(
            "residual",
            money("남은 금액", "company_currency_id")
                .help("차변이면 받을 돈, 대변이면 줄 돈이고 0보다 작습니다.")
                .stored(),
        )
        .field(
            "residual_currency",
            money("남은 외화 금액", "currency_id").stored(),
        )
        .field("is_open", boolean("미결").stored().indexed())
        .field(
            "open_due",
            date("기한").compute(books::open_due, &["due", "release_on", "is_open"]),
        )
        .compute(
            &["residual", "residual_currency", "is_open"],
            residual::of_lines,
            &[
                "state",
                "balance",
                "amount_currency",
                "account_id.can_match",
                "debit_match_ids.amount",
                "debit_match_ids.amount_currency",
                "credit_match_ids.amount",
                "credit_match_ids.amount_currency",
            ],
        )
}
