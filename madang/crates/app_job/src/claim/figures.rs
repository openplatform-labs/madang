//! What a turn comes to: exactly what its invoice says once there is one, and before that what it would say.

use super::{LINE, MODEL, lines};
use app_account::entry;
use app_sale::billing::{Bill, Deposits, preview};
use mbase::{Dec, Error, Res};
use mkernel::*;

pub(super) const NONE: &str = "none";

pub(super) fn register(model: ModelBuilder<'_>) -> ModelBuilder<'_> {
    let states = [
        (NONE, "송장 없음"),
        ("draft", "송장 초안"),
        ("posted", "전기됨"),
        ("partial", "일부 받음"),
        ("paid", "모두 받음"),
        ("reversed", "환불함"),
    ];
    let live = |label: &str| money(label, "currency_id");
    model
        .field(
            "invoice_state",
            choice("송장과 수금", &states)
                .compute(
                    invoice_state,
                    &["invoice_id.state", "invoice_id.payment_state"],
                )
                .stored()
                .indexed(),
        )
        .field(
            "held_open",
            live("기한 없는 유보금")
                .compute(held_open, &["invoice_id.held_open"])
                .stored()
                .help("전기한 송장에 남아 있고, 받을 날을 아직 정하지 않은 유보금입니다."),
        )
        .field(
            "deducted",
            live("선급금 빼기").help("기성과 같은 비율로 뺍니다. 세금은 뺀 금액입니다."),
        )
        .field("held", live("유보금"))
        .field(
            "receivable",
            live("이번에 받을 돈")
                .help("기성에서 선급금과 유보금을 뺀 금액입니다. 세금은 더하지 않았습니다."),
        )
        .field("tax", live("세액"))
        .field(
            "payable",
            live("세금을 더해 받을 돈").help("송장의 합계에서 유보금을 뺀 것입니다."),
        )
        .compute(
            &["deducted", "held", "receivable", "tax", "payable"],
            fill,
            &[
                "state",
                "held_percent",
                "line_ids.agreed",
                "line_ids.sale_line_id.invoiced_amount",
                "order_id.deposit_ids.open",
                "invoice_id.state",
                "invoice_id.held",
                "invoice_id.total",
                "invoice_id.item_ids.untaxed",
            ],
        )
}

pub(super) fn currency(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let currency = tx.link(MODEL, *id, "order_id.currency_id")?;
        tx.assign(MODEL, *id, "currency_id", currency)?;
    }
    Ok(())
}

pub(super) fn sums(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = tx.links(MODEL, *id, "line_ids")?;
        for name in ["contract", "before", "upto", "claimed", "agreed"] {
            let sum = tx.sum(LINE, &own, name)?;
            tx.assign(MODEL, *id, name, sum)?;
        }
        let (upto, contract) = (tx.sum(LINE, &own, "upto")?, tx.sum(LINE, &own, "contract")?);
        tx.assign(MODEL, *id, "percent", lines::share(upto, contract)?)?;
    }
    Ok(())
}

fn invoice_state(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut state = NONE.to_string();
        if tx.link(MODEL, *id, "invoice_id")?.is_some() {
            state = match tx.text(MODEL, *id, "invoice_id.state")?.as_str() {
                "draft" => "draft".to_string(),
                "posted" => match tx.text(MODEL, *id, "invoice_id.payment_state")?.as_str() {
                    "partial" => "partial".to_string(),
                    "paid" => "paid".to_string(),
                    "reversed" => "reversed".to_string(),
                    _ => "posted".to_string(),
                },
                _ => NONE.to_string(),
            };
        }
        tx.assign(MODEL, *id, "invoice_state", state)?;
    }
    Ok(())
}

fn held_open(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut open = Dec::ZERO;
        if tx.link(MODEL, *id, "invoice_id")?.is_some() {
            open = tx.dec(MODEL, *id, "invoice_id.held_open")?;
        }
        tx.assign(MODEL, *id, "held_open", open)?;
    }
    Ok(())
}

#[derive(Default)]
struct Figures {
    untaxed: Dec,
    deducted: Dec,
    held: Dec,
    tax: Dec,
    total: Dec,
}

pub(super) fn bill_of(tx: &mut Tx, id: i64) -> Res<Option<Bill>> {
    let wants = lines::wants(tx, id)?;
    let order = tx.link(MODEL, id, "order_id")?;
    Ok(order.filter(|_| !wants.is_empty()).map(|order| Bill {
        order,
        wants,
        deposits: Deposits::InStep,
        is_claim: true,
    }))
}

fn figures(tx: &mut Tx, id: i64) -> Res<Figures> {
    if let Some(invoice) = tx.link(MODEL, id, "invoice_id")?
        && tx.text(entry::MODEL, invoice, "state")? != "cancelled"
    {
        let mut deducted = Dec::ZERO;
        for item in tx.links(entry::MODEL, invoice, "item_ids")? {
            if tx.link(entry::LINE, item, "sale_deposit_id")?.is_some() {
                deducted = deducted.sub(tx.dec(entry::LINE, item, "untaxed")?)?;
            }
        }
        return Ok(Figures {
            untaxed: tx.dec(entry::MODEL, invoice, "untaxed")?,
            deducted,
            held: tx.dec(entry::MODEL, invoice, "held")?,
            tax: tx.dec(entry::MODEL, invoice, "tax")?,
            total: tx.dec(entry::MODEL, invoice, "total")?,
        });
    }
    let Some(bill) = bill_of(tx, id)? else {
        return Ok(Figures::default());
    };
    let found = match preview(tx, &bill) {
        Ok(found) => found,
        // Whoever claims or agrees gets to hear why. Here there is only nothing to show.
        Err(Error::Invalid(_)) => return Ok(Figures::default()),
        Err(other) => return Err(other),
    };
    Ok(Figures {
        untaxed: found.untaxed,
        deducted: found.deducted,
        held: lines::to_hold(tx, id)?.min(found.total.max(Dec::ZERO)),
        tax: found.tax,
        total: found.total,
    })
}

fn fill(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let found = tx.sudo(|tx| figures(tx, *id))?;
        tx.assign(MODEL, *id, "deducted", found.deducted)?;
        tx.assign(MODEL, *id, "held", found.held)?;
        tx.assign(MODEL, *id, "receivable", found.untaxed.sub(found.held)?)?;
        tx.assign(MODEL, *id, "tax", found.tax)?;
        tx.assign(MODEL, *id, "payable", found.total.sub(found.held)?)?;
    }
    Ok(())
}
