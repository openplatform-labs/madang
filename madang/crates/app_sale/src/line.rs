//! The lines of an order: what is sold at which price, and how far it has got. Headings and notes stand between them.

mod amounts;
mod fill;
mod guard;
mod parts;
mod price;
mod progress;
mod screens;

pub(crate) use fill::wording;
pub use parts::is_by_amount;
pub(crate) use parts::{BY_AMOUNT, Got, got, left_to_claims, said};
pub use price::fix as fix_price;
pub(crate) use price::release as release_price;
pub(crate) use progress::in_unit;
pub(crate) use screens::screens;

use crate::order;
use app_account::{entry, tax};
use app_base::{product, unit};
use app_crm::{MANAGER, OWN};
use app_stock::moves;
use mbase::Res;
use mkernel::*;

pub const MODEL: &str = "sale.order.line";

pub(crate) const ITEM: &str = "item";
const KINDS: [(&str, &str); 3] = [(ITEM, "품목"), ("section", "제목"), ("note", "메모")];

/// The invoicing rules, which the product has too.
pub(crate) const RULES: [(&str, &str); 3] = [
    ("ordered", "주문한 수량"),
    ("delivered", "출고한 수량"),
    (BY_AMOUNT, "금액으로"),
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "주문 품목")
        .order("order_id, sequence, id")
        .search_by(&["product_id.label", "name", "order_id.name"])
        .title("label")
        .permit(OWN, "r", field("order_id").allows(Access::Read))
        .permit(OWN, "cud", field("order_id").allows(Access::Update))
        .permit(
            app_account::READER,
            "r",
            field("order_id").allows(Access::Read),
        )
        .done()?;
    what(b)?;
    amounts::register(b)?;
    of_the_order(b)?;
    order::register_sums(b)?;
    progress::register(b)?;
    parts::register(b)?;
    guard::register(b)
}

fn what(b: &mut Builder) -> Res<()> {
    let choices = field("template_id")
        .eq(this("product_id.template_id"))
        .and(field("attribute_id.makes_variants").eq(false));
    b.extend(MODEL)
        .field(
            "order_id",
            many2one("주문", order::MODEL)
                .required()
                .on_delete_cascade(),
        )
        .field("sequence", integer("순서").default(10))
        .field("kind", choice("종류", &KINDS).required().default(ITEM))
        .field(
            "product_id",
            many2one("상품", product::MODEL)
                .on_delete_restrict()
                .check_company()
                .limit_to(field("can_sell").eq(true))
                .indexed(),
        )
        .field(
            "option_ids",
            many2many("옵션", product::OPTION)
                .limit_to(choices)
                .help("주문할 때 고르는 옵션입니다."),
        )
        .field(
            "name",
            text("설명")
                .compute(fill::name, &["product_id"])
                .reads(&[product::MODEL, product::TEMPLATE])
                .stored()
                .editable()
                .help("견적서와 송장에서 상품 아래에 적습니다."),
        )
        .field("quantity", decimal("수량").digits(4).default(1))
        .field(
            "unit_id",
            many2one("단위", unit::MODEL)
                .on_delete_restrict()
                .limit_to(unit::like("product_id.unit_id"))
                .compute(fill::unit, &["product_id"])
                .reads(&["product_id.unit_id"])
                .stored()
                .editable(),
        )
        .field(
            "is_goods",
            boolean("물품")
                .compute(fill::is_goods, &["product_id"])
                .reads(&["product_id.type"])
                .stored(),
        )
        .field(
            "invoice_rule",
            choice("청구 기준", &RULES)
                .compute(fill::invoice_rule, &["product_id"])
                .reads(&["product_id.invoice_rule"])
                .stored()
                .editable()
                .help("'금액으로'는 공사나 용역처럼 한 일을 여러 번에 나누어 금액으로 청구하는 서비스에 씁니다."),
        )
        .field(
            "tax_ids",
            many2many("세금", tax::MODEL)
                .copy()
                .limit_to(tax::usable("sale", "order_id.company_id"))
                .compute(fill::taxes, &["product_id", "kind", "order_id.partner_id"])
                .reads(&["order_id.company_id", "order_id.partner_id.commercial_id"])
                .reads(tax::READS)
                .stored()
                .editable(),
        )
        .field(
            "label",
            text("품목")
                .compute(
                    fill::label,
                    &["order_id.name", "product_id.full_name", "name"],
                )
                .stored(),
        )
        .done()
}

/// What the line shows of its order, stored for lists and figures.
fn of_the_order(b: &mut Builder) -> Res<()> {
    let of = |label: &str, name: &str| related(label, &format!("order_id.{name}")).stored();
    b.extend(MODEL)
        .field("state", of("상태", "state").indexed())
        .field("date", of("견적일", "date"))
        .field("confirmed_on", of("주문일", "confirmed_on").indexed())
        .field("ship_date", of("출고 예정일", "ship_date"))
        .field("partner_id", of("고객", "commercial_id").indexed())
        .field("user_id", of("담당자", "user_id"))
        .field("team_id", of("영업팀", "team_id"))
        .field("company_id", of("회사", "company_id"))
        .field("currency_id", of("통화", "currency_id"))
        .field(
            "company_currency_id",
            of("회사 통화", "company_currency_id"),
        )
        .field(
            "category_id",
            related("분류", "product_id.category_id").stored(),
        )
        .done()
}

/// The documents that a line leads to.
pub(crate) fn links(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .field(
            "move_ids",
            one2many("출고 품목", moves::MODEL, crate::delivery::LINE),
        )
        .field(
            "item_ids",
            one2many("송장 품목", entry::LINE, "sale_line_id"),
        )
        .done()
}

/// Fields that only managers see.
fn secret(field: Field) -> Field {
    field.groups(&[MANAGER])
}
