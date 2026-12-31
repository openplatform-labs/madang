//! The lines of orders: what is bought and for how much, and how much of it has come and is billed.

mod amounts;
mod guards;
mod parts;
mod price;
mod progress;
mod promise;

pub(crate) use amounts::{TO_BILL, still_to_bill};
pub(crate) use parts::{BY_AMOUNT, check_currency, is_by_amount, said, share};
pub(crate) use price::what;
pub(crate) use progress::{billed, exact, progress};
pub use promise::{promised, promised_on};

use crate::{MANAGER, USER, order};
use app_account::{READER, settings, tax};
use app_base::{currency, product, unit, vendor};
use app_stock::{moves, warehouse};
use mbase::{Dec, Res};
use mkernel::*;

pub const MODEL: &str = "purchase.order.line";

const KINDS: [(&str, &str); 3] = [("item", "품목"), ("section", "제목"), ("note", "메모")];
/// When the vendor may bill, which the product says too.
pub(crate) const BASES: [(&str, &str); 3] = [
    ("received", "받은 만큼"),
    ("ordered", "주문한 만큼"),
    (BY_AMOUNT, "금액으로"),
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let model = b.model(MODEL, "발주 품목");
    let model = item(model);
    let model = prices(model);
    let model = context(model);
    model
        .title("label")
        .order("order_id desc, sequence, id")
        .search_by(&[
            "product_id.label",
            "name",
            "order_id.name",
            "partner_id.label",
        ])
        .constraint(&["kind", "product_id", "unit_id"], guards::check_product)
        .constraint(
            &["quantity", "discount", "unit_price"],
            guards::check_numbers,
        )
        .constraint(
            &[
                "quantity",
                "needed",
                "unit_price",
                "untaxed",
                "total",
                "book_untaxed",
            ],
            guards::check_size,
        )
        .constraint(&["basis", "product_id", "tax_ids"], parts::check_basis)
        .on_create(guards::added)
        .on_change(&["order_id"], guards::keep_order)
        .on_change(&["product_id", "unit_id", "kind"], guards::keep_product)
        .on_change(&["basis"], parts::keep_basis)
        .on_change(&["quantity"], guards::follow_quantity)
        .on_change(&["unit_price", "discount", "tax_ids"], guards::follow_price)
        .on_delete(guards::keep_ordered)
        .permit(USER, "crud", field("order_id").allows(Access::Read))
        .permit(READER, "r", field("order_id").allows(Access::Read))
        .done()?;
    b.extend(order::MODEL)
        .field("line_ids", one2many("품목", MODEL, "order_id").copy())
        .done()
}

fn item(model: ModelBuilder<'_>) -> ModelBuilder<'_> {
    model
        .field(
            "order_id",
            many2one("발주", order::MODEL)
                .required()
                .on_delete_cascade(),
        )
        .field("sequence", integer("순서").default(10))
        .field("kind", choice("종류", &KINDS).required().default("item"))
        .field(
            "product_id",
            many2one("상품", product::MODEL)
                .on_delete_restrict()
                .limit_to(field("can_buy").eq(true).and(field("active").eq(true))),
        )
        .field(
            "name",
            text("내용")
                .compute(price::name, &["product_id"])
                .reads(&["product_id.label", "order_id.partner_id"])
                .reads(vendor::READS)
                .stored()
                .editable(),
        )
        .field("quantity", decimal("수량").digits(4).default(1))
        .field(
            "unit_id",
            many2one("단위", unit::MODEL)
                .on_delete_restrict()
                .limit_to(unit::like("product_id.unit_id"))
                .compute(price::usual_unit, &["product_id"])
                .reads(&["product_id.unit_id", "order_id.partner_id"])
                .reads(vendor::READS)
                .stored()
                .editable(),
        )
        .field(
            "basis",
            choice("청구 기준", &BASES)
                .compute(progress::basis, &["product_id"])
                .reads(&["product_id.type", "product_id.purchase_basis"])
                .stored()
                .editable()
                .help(
                    "'금액으로'는 외주처럼 한 일을 여러 번에 나누어 금액으로 청구받는 서비스에 씁니다.",
                ),
        )
        .field(
            "needed",
            decimal("재고 단위 수량")
                .compute(progress::needed, &["quantity", "unit_id", "product_id"])
                .reads(&["product_id.unit_id"])
                .reads(unit::READS)
                .stored(),
        )
}

fn prices(model: ModelBuilder<'_>) -> ModelBuilder<'_> {
    let mut reads = vec![
        "order_id.state",
        "order_id.company_id",
        "product_id.cost",
        "product_id.unit_id",
    ];
    reads.extend_from_slice(vendor::READS);
    model
        .field(
            "list_price",
            decimal("공급처 단가").digits(4).stored().editable(),
        )
        .field(
            "list_discount",
            decimal("공급처 할인(%)").digits(2).stored().editable(),
        )
        .field("delay_days", integer("걸리는 날").stored().editable())
        .compute_reading(
            &["list_price", "list_discount", "delay_days"],
            price::ask_vendor,
            &[
                "product_id",
                "quantity",
                "unit_id",
                "order_id.partner_id",
                "order_id.currency_id",
                "order_id.date",
            ],
            &reads,
        )
        .field("unit_price", decimal("단가").digits(4).stored().editable())
        .field("discount", decimal("할인(%)").digits(2).stored().editable())
        // What the vendor asked when the price was taken over.
        .field("taken_terms", text("가져온 조건").stored().editable())
        .compute(
            &["unit_price", "discount", "taken_terms"],
            price::terms,
            &["product_id", "list_price", "list_discount"],
        )
        .field(
            "tax_ids",
            many2many("세금", tax::MODEL)
                .copy()
                .limit_to(tax::usable("purchase", "order_id.company_id"))
                .compute(
                    price::usual_taxes,
                    &["product_id", "kind", "order_id.partner_id"],
                )
                .reads(&["order_id.company_id"])
                .reads(tax::READS)
                .stored()
                .editable(),
        )
        .field(
            "currency_id",
            related("통화", "order_id.currency_id").stored(),
        )
        .field("untaxed", money("공급가액", "currency_id").stored())
        .field("tax", money("세액", "currency_id").stored())
        .field("total", money("합계", "currency_id").stored())
        .compute_reading(
            &["untaxed", "tax", "total"],
            amounts::of_lines,
            amounts::DEPENDS,
            &[currency::MODEL, settings::MODEL, tax::MODEL],
        )
        .field(
            "book_untaxed",
            money("공급가액(회사 통화)", "company_currency_id")
                .compute(amounts::in_books, &["untaxed", "order_id.rate"])
                .stored(),
        )
}

/// What lists and other models need to know of the order.
fn context(model: ModelBuilder<'_>) -> ModelBuilder<'_> {
    model
        .field(
            "partner_id",
            related("공급처", "order_id.partner_id").stored(),
        )
        .field(
            "state",
            related("상태", "order_id.state").stored().indexed(),
        )
        .field(
            "ordered_date",
            related("발주일", "order_id.ordered_date").stored(),
        )
        .field(
            "expected",
            related("입고 예정일", "order_id.expected").stored(),
        )
        .field(
            "company_id",
            related("회사", "order_id.company_id").stored(),
        )
        .field(
            "warehouse_id",
            many2one("받을 창고", warehouse::MODEL)
                .compute(progress::warehouse, &["order_id.warehouse_id"])
                .stored(),
        )
        .field(
            "company_currency_id",
            related("회사 통화", "order_id.company_currency_id").stored(),
        )
        .field(
            "label",
            text("이름")
                .compute(
                    price::label,
                    &["name", "product_id.full_name", "order_id.name"],
                )
                .stored(),
        )
}

/// How far a line has come, once the lines of receipts and bills lead to it.
pub(crate) fn register_progress(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .field("received", decimal("받은 수량").stored())
        .field("to_receive", decimal("받을 수량").stored())
        .field("billed", decimal("청구받은 수량").stored())
        .field("to_bill", decimal("청구받을 수량").stored())
        // The same as `to_bill` in the unit in which the product is counted, which is exact.
        .field("owed", decimal("청구받을 재고 단위 수량").stored())
        .compute_reading(
            &["received", "to_receive", "billed", "to_bill", "owed"],
            progress::fill,
            &[
                "needed",
                "basis",
                "unit_id",
                "state",
                "move_ids.state",
                "move_ids.done",
                "move_ids.needed",
                "move_ids.source_id",
                "move_ids.target_id",
                "bill_item_ids.kind",
                "bill_item_ids.quantity",
                "bill_item_ids.unit_id",
                "bill_item_ids.item_of.state",
                "bill_item_ids.item_of.kind",
            ],
            &[
                "product_id.unit_id",
                unit::MODEL,
                "move_ids.source_id.kind",
                "move_ids.target_id.kind",
            ],
        )
        .constraint(&["billed"], progress::keep_refunds_below)
        .field(
            "billed_amount",
            money("청구받은 금액", "currency_id").stored().help(
                "금액으로 청구받는 품목에만 있습니다. 단가처럼 세금을 더하기 전이고, 초안도 셉니다.",
            ),
        )
        .field(
            "open_amount",
            money("청구받을 금액", "currency_id")
                .stored()
                .help("금액으로 청구받는 품목에서 아직 청구서가 없는 금액입니다."),
        )
        .compute_reading(
            &["billed_amount", "open_amount"],
            parts::fill,
            &[
                "basis",
                "state",
                "quantity",
                "unit_price",
                "discount",
                "currency_id",
                "bill_item_ids.kind",
                "bill_item_ids.quantity",
                "bill_item_ids.unit_price",
                "bill_item_ids.discount",
                "bill_item_ids.item_of.state",
                "bill_item_ids.item_of.kind",
            ],
            &["bill_item_ids.currency_id", currency::MODEL],
        )
        .constraint(&["billed_amount"], parts::keep_refunds_below)
        .field(
            "awaited",
            date("입고 예정일")
                .compute(progress::awaited, &["expected", "state", "to_receive"])
                .stored(),
        )
        .done()?;
    // Who buys knows what it costs.
    b.extend(moves::MODEL)
        .change("unit_cost", |f| {
            f.groups(&[app_stock::MANAGER, USER, MANAGER])
        })
        .done()
}

/// Whether the line is about goods, which come with a receipt.
pub(crate) fn is_goods(tx: &mut Tx, id: i64) -> Res<bool> {
    if tx.link(MODEL, id, "product_id")?.is_none() {
        return Ok(false);
    }
    Ok(tx.text(MODEL, id, "product_id.type")? == "goods")
}

/// The price of one unit in which the product is counted, after the discount and without tax, in the currency of the
/// order and not rounded to it.
pub fn net_price(tx: &mut Tx, id: i64) -> Res<Dec> {
    amounts::net_price(tx, id)
}
