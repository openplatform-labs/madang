use super::super::{CANCELLED, CONFIRMED, DRAFT, MODEL, QUOTATION, SENT};
use app_crm::MANAGER;
use mkernel::{field, today};
use mui::*;

/// What is worth a word in the header. Before, there is nothing to tell.
const MOVING: [&str; 2] = ["partial", "full"];
const BILLING: [&str; 4] = ["due", "claims", "refund", "done"];

/// The steps behind an order. A chance has them too, with a longer way to the documents.
pub(crate) fn delivered(path: &str) -> Step {
    Step::new("delivery", "출고", path)
        .hint("주문을 확정하면 저절로 계획합니다.")
        .done_when(field("state").eq("done"))
}

pub(crate) fn invoiced(path: &str) -> Step {
    Step::new("invoice", "청구", path)
        .hint("송장을 만들면 보입니다.")
        .done_when(field("state").eq("posted"))
}

/// `path` leads to the invoices.
pub(crate) fn paid(path: &str) -> Step {
    let path = format!("{path}.line_ids.debit_match_ids.credit_move_id.payment_id");
    Step::new("payment", "수금", &path).hint("전기한 송장으로 받습니다.")
}

/// Sections that others can change: `main`, `delivery`, `more`; tables: `line_ids`, `progress_ids`, `deposit_ids`.
pub(super) fn screens(s: &mut Screens) {
    let is_quotation = field("state").is_in(QUOTATION);
    let is_order = field("state").eq(CONFIRMED);
    let is_due = field("invoice_state").eq("due");
    let has_bills = is_due
        .clone()
        .or(field("invoiced_total").ne(0))
        .or(field("deposit_ids").is_set());
    // Before that, it would only repeat the lines.
    let has_progress = has_bills.clone().or(field("delivery_state").is_in(MOVING));
    s.form(
        FormView::new(MODEL)
            .kind("kind")
            .track("state", &[CANCELLED])
            .amount("합계", "total")
            .facts(&["partner_id"])
            .fact_when("valid_until", is_quotation.clone())
            .facts(&["confirmed_on"])
            .fact_when("delivery_state", field("delivery_state").is_in(MOVING))
            .fact_when("invoice_state", field("invoice_state").is_in(BILLING))
            .facts(&["user_id"])
            .edit_first_when(is_quotation.clone().and(field("line_ids").is_empty()))
            .next_when("confirm", field("state").eq(SENT))
            .next_when("send", field("state").eq(DRAFT))
            .next_when("replan", field("has_missing").eq(true))
            .next_when("invoice", field("invoice_state").is_in(["due", "refund"]))
            .next("reset")
            .locked_when(field("state").eq(CANCELLED).or(field("is_locked").eq(true)))
            .warning(
                Tone::Warn,
                "유효 기한이 지났습니다. 고객과 다시 확인하고 기한을 늘리십시오.",
                is_quotation.clone().and(field("valid_until").lt(today())),
            )
            .warning(
                Tone::Warn,
                "보내지도 않았고 출고 예정도 없는 품목이 있습니다.",
                field("has_missing").eq(true),
            )
            .warning(
                Tone::Bad,
                "보낸 것보다 많이 청구했습니다. 환불을 만드십시오.",
                field("invoice_state").eq("refund"),
            )
            .warning(
                Tone::Info,
                "잠근 주문입니다. 품목을 바꾸려면 잠금을 풀어야 합니다.",
                field("is_locked").eq(true),
            )
            .step(Step::this("sale", "주문").done_when(is_order.clone()))
            .step(delivered("transfer_ids"))
            .step(invoiced("item_ids.item_of"))
            .step(paid("item_ids.item_of"))
            .section(
                Section::new("main", "거래 조건")
                    .item(Item::new("partner_id").readonly_when(is_order.clone()))
                    .item(Item::new("date").readonly_when(is_order.clone()))
                    .item(Item::new("valid_until").when(is_quotation))
                    .item(Item::new("ship_date"))
                    .item(
                        Item::new("pricelist_id")
                            .internal()
                            .readonly_when(is_order.clone()),
                    )
                    .fields(&["term_id", "customer_ref"])
                    .item(Item::new("lead_id").internal()),
            )
            .lines(
                Lines::new("line_ids", "품목")
                    .column(LineField::new("product_id").wide())
                    .columns(&["option_ids", "name"])
                    .column(LineField::new("quantity").narrow())
                    .columns(&["unit_id", "unit_price"])
                    .column(LineField::new("discount").narrow().hide_zero())
                    .columns(&["tax_ids"])
                    .column(LineField::new("invoice_rule").narrow().internal())
                    .column(LineField::new("margin").internal().groups(&[MANAGER]))
                    // Headings show the sum of the last column.
                    .columns(&["untaxed"])
                    .sections("kind", "name")
                    .sequence("sequence")
                    .fixed_when(field("state").eq(CONFIRMED).and(field("kind").eq("item")))
                    .empty("품목이 없습니다. 상품을 고르면 가격과 세금이 채워집니다."),
            )
            .totals(
                Totals::new()
                    .row("공급가액", "untaxed")
                    .row("세액", "tax")
                    .total("합계", "total"),
            )
            .lines(
                Lines::new("progress_ids", "출고와 청구")
                    .internal()
                    .when(has_progress.clone())
                    .column(LineField::new("product_id").wide())
                    .columns(&["quantity", "unit_id"])
                    .column(LineField::new("delivered").hide_zero())
                    .column(LineField::new("returned").hide_zero())
                    .column(LineField::new("planned").hide_zero())
                    .column(LineField::new("invoiced").hide_zero())
                    .column(LineField::new("to_invoice").hide_zero())
                    .column(LineField::new("invoiced_amount").hide_zero())
                    .column(LineField::new("open_amount").hide_zero())
                    .readonly(),
            )
            .lines(
                Lines::new("deposit_ids", "선급금")
                    .internal()
                    .when(field("deposit_ids").is_set())
                    .columns(&["name", "date", "total"])
                    .column(LineField::new("deducted").hide_zero())
                    .column(LineField::new("open").hide_zero())
                    .columns(&["state"])
                    .readonly(),
            )
            .section(
                Section::new("invoice", "청구 금액")
                    .internal()
                    .when(has_bills)
                    .fields(&["invoiced_total"])
                    .item(Item::new("deposit_open").when(field("deposit_ids").is_set()))
                    .item(Item::new("to_invoice_total").when(is_due)),
            )
            .section(
                Section::new("delivery", "주소와 창고")
                    .fields(&["delivery_partner_id", "invoice_partner_id"])
                    .item(
                        Item::new("delivery_partner_id.address")
                            .label("배송 주소")
                            .wide()
                            .when(field("delivery_partner_id").is_set()),
                    )
                    .fields(&["warehouse_id"]),
            )
            .section(
                Section::new("more", "그 밖")
                    .fields(&["user_id"])
                    .item(Item::new("team_id").internal())
                    .item(Item::new("tag_ids").internal())
                    .item(Item::new("company_id").internal())
                    .item(Item::new("margin").internal().groups(&[MANAGER]))
                    .item(Item::new("margin_percent").internal().groups(&[MANAGER]))
                    .item(Item::new("note").wide()),
            ),
    );
}
