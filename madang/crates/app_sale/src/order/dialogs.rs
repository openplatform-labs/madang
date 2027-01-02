//! What the buttons of an order ask.

use super::{MODEL, items};
use crate::{billing, line, one};
use mbase::Res;
use mcalc::money;
use mkernel::*;
use mui::*;

pub(super) const SOME: &str = "sale.invoice_some";
pub(super) const DEPOSIT: &str = "sale.deposit";
pub(super) const SERVE: &str = "sale.serve";

const LATE: &str = "유효 기한이 지난 견적입니다. 고객과 다시 확인했으면 그대로 확정하십시오.";
const WIN: &str = "이 견적은 진행 중인 기회에서 나왔습니다.";

const OVER: &str = "확정하면 이 고객의 여신 한도를 넘습니다. 그래도 팔기로 했으면 확정하십시오.";

/// The question before an order is confirmed, if there is something to ask. There is a dialog for each answer.
pub(super) fn confirming(is_over: bool, is_late: bool, has_chance: bool) -> Option<String> {
    if !(is_over || is_late || has_chance) {
        return None;
    }
    let mut name = "sale.confirm".to_string();
    for (is_so, end) in [(is_over, "_over"), (is_late, "_late"), (has_chance, "_win")] {
        if is_so {
            name.push_str(end);
        }
    }
    Some(name)
}

pub(super) fn screens(s: &mut Screens) {
    s.button(MODEL, "send", Button::new().icon(Icon::Send));
    s.button(MODEL, "confirm", Button::new().icon(Icon::Check));
    s.button(
        MODEL,
        "invoice",
        Button::new()
            .icon(Icon::Money)
            .label_when(field("invoice_state").eq("refund"), "환불 만들기"),
    );
    s.button(MODEL, "replan", Button::new().icon(Icon::Truck));
    s.button(MODEL, "reprice", Button::new().icon(Icon::Refresh));
    s.button(MODEL, "reset", Button::new().icon(Icon::Undo));
    s.button(MODEL, "lock", Button::new().icon(Icon::Lock));
    s.button(MODEL, "cancel", Button::new().danger());

    let win = || {
        Param::check("win", "기회를 수주로 바꾸기")
            .help("예상 매출도 이 주문의 공급가액으로 바꿉니다.")
    };
    for (is_over, is_late, has_chance) in [
        (false, false, true),
        (false, true, false),
        (false, true, true),
        (true, false, false),
        (true, false, true),
        (true, true, false),
        (true, true, true),
    ] {
        let name = confirming(is_over, is_late, has_chance).unwrap_or_default();
        let says = [(is_over, OVER), (is_late, LATE), (has_chance, WIN)];
        let says = says.iter().filter(|(is_so, _)| *is_so).map(|(_, it)| *it);
        let mut dialog = DialogView::new(&name, "주문을 확정합니다", MODEL)
            .note(&says.collect::<Vec<&str>>().join(" "));
        if has_chance {
            dialog = dialog.param(win());
        }
        let label = if is_over || is_late {
            "그대로 확정"
        } else {
            "확정"
        };
        s.dialog(dialog.run("confirm", label));
    }
    let table = |title: &str, count: &str| {
        Param::table(
            "lines",
            title,
            vec![
                Param::text("product", "품목"),
                Param::number("quantity", count, 4),
            ],
        )
    };
    s.dialog(
        DialogView::new(SOME, "일부만 청구합니다", MODEL)
            .note("청구할 수 있는 만큼 적어 두었습니다. 이번에 뺄 품목은 0으로 하십시오. 금액은 단가처럼 세금을 더하기 전입니다.")
            .param(Param::table(
                "lines",
                "품목",
                vec![
                    Param::text("product", "품목"),
                    Param::number("quantity", "이번에 청구", 4)
                        .when(field("line_ids.to_invoice").gt(0)),
                    Param::number("amount", "이번 금액", 6)
                        .when(field("line_ids.open_amount").gt(0)),
                ],
            ))
            .param(
                Param::check("takes_deposits", "선급금 빼기")
                    .when(field("deposit_ids").is_set())
                    .help("켜지 않으면 선급금은 마지막 송장에서 뺍니다."),
            )
            .prefill(open_lines)
            .run("invoice_some", "송장 만들기"),
    );
    s.dialog(
        DialogView::new(DEPOSIT, "선급금을 청구합니다", MODEL)
            .note("비율과 금액 가운데 하나만 적으십시오. 비율은 주문 합계에서 셈합니다. 마지막 송장에서 정확히 뺍니다.")
            .param(Param::number("percent", "비율(%)", 2).placeholder("30"))
            .param(Param::number("amount", "금액(세금 포함)", 6))
            .prefill(nothing_yet)
            .run("deposit", "송장 만들기"),
    );
    s.dialog(
        DialogView::new(SERVE, "마친 수량을 적습니다", MODEL)
            .note("출고하지 않는 서비스에서 이제까지 한 만큼을 모두 더해 적습니다. 적은 만큼 청구할 수 있습니다.")
            .param(table("서비스", "마친 수량"))
            .prefill(services)
            .run("serve", "저장"),
    );
}

/// What can be invoiced now, for the table.
fn open_lines(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    let id = one(ids)?;
    let mut rows = Vec::new();
    for (own, open) in billing::due(tx, id)?.wants {
        let name = tx.text(line::MODEL, own, "product_id.full_name")?;
        if line::is_by_amount(tx, own)? {
            rows.push(Cmd::Create(vals! {
                "id" => own,
                "product" => format!("{name} (남은 {})", open.grouped(money::digits(open))),
                "amount" => open,
            }));
            continue;
        }
        let unit = tx.link_label(line::MODEL, own, "unit_id")?;
        rows.push(Cmd::Create(vals! {
            "id" => own,
            "product" => format!("{name} (남은 {} {unit})", open.shown()),
            "quantity" => open,
        }));
    }
    Ok(vals! { "lines" => rows, "takes_deposits" => false })
}

fn nothing_yet(_: &mut Tx, _: &[i64], _: &Vals) -> Res<Vals> {
    Ok(Vals::new())
}

fn services(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    let id = one(ids)?;
    let mut rows = Vec::new();
    for own in items(tx, id)? {
        let is_ours = !tx.flag(line::MODEL, own, "is_goods")?
            && tx.text(line::MODEL, own, "invoice_rule")? == "delivered";
        if is_ours {
            let name = tx.text(line::MODEL, own, "product_id.full_name")?;
            let unit = tx.link_label(line::MODEL, own, "unit_id")?;
            let quantity = tx.dec(line::MODEL, own, "quantity")?;
            rows.push(Cmd::Create(vals! {
                "id" => own,
                "product" => format!("{name} (주문 {} {unit})", quantity.shown()),
                "quantity" => tx.dec(line::MODEL, own, "served")?,
            }));
        }
    }
    Ok(vals! { "lines" => rows })
}
