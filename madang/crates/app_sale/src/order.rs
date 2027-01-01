//! Quotations and orders. A quotation that the customer accepts becomes the order, under the same number.

mod actions;
mod dialogs;
mod fill;
mod guard;
mod mail;
pub(crate) mod screens;
mod state;
mod sums;

pub(crate) use guard::check_open;
pub(crate) use screens::{LINES, ORDERS, QUOTES, delivered, invoiced, paid, screens};
pub(crate) use state::confirm_on;
pub use state::{cancel, confirm, lock, reset, send, unlock};
pub(crate) use sums::{DEPENDS, READS, document, of_lines, priced, rounding};
pub use sums::{goal, value_of};

use crate::line;
use app_account::term;
use app_base::{currency, partner, pricelist};
use app_crm::{ALL, MANAGER, OWN, own_or_nobodys, sellers, tag, team};
use app_stock::warehouse;
use mbase::Res;
use mkernel::*;

pub const MODEL: &str = "sale.order";

pub(crate) const DRAFT: &str = "draft";
pub(crate) const SENT: &str = "sent";
pub(crate) const CONFIRMED: &str = "confirmed";
pub(crate) const CANCELLED: &str = "cancelled";
/// A quotation is all that the customer hasn't answered yet.
pub(crate) const QUOTATION: [&str; 2] = [DRAFT, SENT];

/// What the paper is called.
const KINDS: [(&str, &str); 2] = [("quotation", "견적"), ("order", "주문")];

const STATES: [(&str, &str); 4] = [
    (DRAFT, "견적 작성"),
    (SENT, "견적 보냄"),
    (CONFIRMED, "주문"),
    (CANCELLED, "취소"),
];

/// How much of the goods has gone.
const DELIVERY: [(&str, &str); 4] = [
    ("none", "보낼 것 없음"),
    ("waiting", "출고 전"),
    ("partial", "일부 출고"),
    ("full", "출고 완료"),
];

/// What there is to do for the invoices.
const INVOICING: [(&str, &str); 6] = [
    ("waiting", "청구 전"),
    ("due", "청구할 것"),
    ("claims", "기성으로 청구"),
    ("refund", "환불할 것"),
    ("done", "청구 완료"),
    ("closed", "청구 마감"),
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.sequence(Sequence::new(MODEL, "판매 주문", "S{yy}{month}-"));
    b.model(MODEL, "판매 주문")
        .field("name", text("번호").readonly().no_copy().numbered(MODEL))
        .order("date desc, id desc")
        .search_by(&["name", "partner_id.label", "customer_ref"])
        .logged()
        .permit(OWN, "cru", own_or_nobodys())
        .permit(ALL, "cru", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .permit(app_account::READER, "r", Domain::All)
        .restrict("crud", in_my_companies())
        .done()?;
    with_whom(b)?;
    when(b)?;
    by_whom(b)
}

pub(crate) fn register_sums(b: &mut Builder) -> Res<()> {
    sums::register(b)?;
    guard::register(b)?;
    actions::register(b)?;
    mail::register(b)
}

fn with_whom(b: &mut Builder) -> Res<()> {
    let address = |label: &str| {
        many2one(label, partner::MODEL)
            .required()
            .check_company()
            .stored()
            .editable()
    };
    b.extend(MODEL)
        .field(
            "partner_id",
            many2one("고객", partner::MODEL)
                .required()
                .check_company()
                .limit_to(field("type").is_in(["company", "person", "contact"]))
                .tracked()
                .indexed(),
        )
        .field(
            "commercial_id",
            many2one("대표 거래처", partner::MODEL)
                .compute(fill::commercial, &["partner_id.commercial_id"])
                .stored()
                .indexed(),
        )
        .field("invoice_partner_id", address("청구지"))
        .field("delivery_partner_id", address("배송지"))
        .compute_reading(
            &["invoice_partner_id", "delivery_partner_id"],
            fill::addresses,
            &["partner_id"],
            &[partner::MODEL],
        )
        .field(
            "pricelist_id",
            many2one("가격표", pricelist::MODEL)
                .check_company()
                .on_delete_restrict()
                .compute(fill::pricelist, &["partner_id"])
                .reads(pricelist::READS)
                .reads(&["company_id"])
                .stored()
                .editable()
                .help("비워 두면 상품의 판매가를 씁니다."),
        )
        .field(
            "currency_id",
            many2one("통화", currency::MODEL)
                .compute(
                    fill::currency,
                    &["pricelist_id.currency_id", "company_id.currency_id"],
                )
                .stored(),
        )
        .field(
            "term_id",
            many2one("결제 조건", term::MODEL)
                .on_delete_restrict()
                .compute(fill::term, &["partner_id"])
                .reads(&["partner_id.commercial_id.payment_term_id"])
                .stored()
                .editable(),
        )
        .field(
            "customer_ref",
            text("고객 발주 번호").no_copy().help("송장에도 적힙니다."),
        )
        .field(
            "note",
            multiline("고객에게 할 말").help("견적서 아래에 적습니다."),
        )
        .done()
}

fn when(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .field(
            "state",
            choice("상태", &STATES)
                .required()
                .default(DRAFT)
                .readonly()
                .no_copy()
                .tracked()
                .indexed(),
        )
        .field(
            "kind",
            choice("종류", &KINDS).compute(fill::kind, &["confirmed_on"]),
        )
        .field(
            "date",
            date("견적일")
                .required()
                .default(today())
                .no_copy()
                .indexed(),
        )
        .field(
            "valid_until",
            date("유효 기한")
                .no_copy()
                .compute(fill::valid_until, &["date"])
                .reads(&["company_id.quotation_days"])
                .stored()
                .editable()
                .tracked(),
        )
        .field(
            "confirmed_on",
            date("주문일").readonly().no_copy().indexed(),
        )
        // The same day once more, written by nothing but the confirmation.
        .field(
            "agreed_on",
            date("확정한 날").readonly().no_copy().groups(&[]),
        )
        .field(
            "ship_date",
            date("출고 예정일")
                .no_copy()
                .tracked()
                .help("비워 두면 주문을 확정하는 날입니다."),
        )
        .field("is_locked", boolean("잠금").readonly().no_copy().tracked())
        .field(
            "is_closed",
            boolean("청구 마감").readonly().no_copy().tracked(),
        )
        .constraint(&["date", "valid_until"], guard::check_dates)
        .done()
}

fn by_whom(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .field(
            "company_id",
            many2one("회사", "res.company")
                .required()
                .default(my_company()),
        )
        .field(
            "company_currency_id",
            related("회사 통화", "company_id.currency_id").stored(),
        )
        .field(
            "warehouse_id",
            many2one("창고", warehouse::MODEL)
                .required()
                .check_company()
                .on_delete_restrict()
                .default_with(warehouse::default_warehouse),
        )
        .field(
            "user_id",
            many2one("담당자", "res.users")
                .default(me())
                .limit_to(sellers())
                .tracked()
                .indexed(),
        )
        .field(
            "team_id",
            many2one("영업팀", team::MODEL)
                .compute(fill::team, &["user_id", "company_id"])
                .reads(team::READS)
                .stored()
                .editable()
                .on_delete_restrict()
                .check_company(),
        )
        .field("tag_ids", many2many("태그", tag::MODEL).copy())
        .done()
}

/// The item lines of an order, without headings and notes.
pub(crate) fn items(tx: &mut Tx, order: i64) -> Res<Vec<i64>> {
    let mut found = Vec::new();
    for id in tx.links(MODEL, order, "line_ids")? {
        if tx.text(line::MODEL, id, "kind")? == line::ITEM {
            found.push(id);
        }
    }
    Ok(found)
}
