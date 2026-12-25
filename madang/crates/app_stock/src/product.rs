//! What a product has to do with the stock.

use crate::{MANAGER, USER, levels, line, moves, quant, refuse, state, value};
use app_base::product;
use mbase::{Dec, Res};
use mkernel::*;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(product::TEMPLATE)
        .field(
            "tracking",
            choice("추적", &crate::lot::TRACKING)
                .required()
                .default("none")
                .help("로트나 일련번호를 고르면 입출고할 때 번호를 적습니다."),
        )
        .constraint(&["tracking", "is_stocked"], check_tracking)
        .on_change(&["unit_id", "type", "is_stocked"], keep_counted)
        .on_change(&["tracking"], keep_tracking)
        .done()?;
    b.extend(product::MODEL)
        .field("quant_ids", one2many("재고", quant::MODEL, "product_id"))
        .field(
            "move_ids",
            one2many("입출고 품목", moves::MODEL, "product_id"),
        )
        .field(
            "line_ids",
            one2many("입출고 내역", line::MODEL, "product_id"),
        )
        .field(
            "stock_currency_id",
            many2one("재고 통화", "res.currency")
                .compute(stock_currency, &[])
                .groups(&[MANAGER]),
        )
        .field(
            "stock_value",
            money("재고 금액", "stock_currency_id")
                .compute(stock_value, &["quant_ids.quantity", "cost"])
                .groups(&[MANAGER]),
        )
        .on_change(&["cost"], keep_cost)
        .action(
            Action::new("revalue", "원가 조정", revalue)
                .visible_when(field("is_stocked").eq(true))
                .groups(&[MANAGER])
                .read_only(),
        )
        .action(
            Action::new("show_stock", "재고 위치", show_stock)
                .visible_when(field("is_stocked").eq(true))
                .groups(&[USER])
                .read_only(),
        )
        .action(
            Action::new("show_lines", "입출고 내역", show_lines)
                .visible_when(field("type").eq("goods"))
                .groups(&[USER])
                .read_only(),
        )
        .done()?;
    levels::register(b)
}

/// Apart from the value, which is rounded to it.
fn stock_currency(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let currency = match tx.company() {
        Some(company) => tx.link("res.company", company, "currency_id")?,
        None => None,
    };
    for id in ids {
        tx.assign(product::MODEL, *id, "stock_currency_id", currency)?;
    }
    Ok(())
}

fn stock_value(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let Some(company) = tx.company() else {
        return Ok(());
    };
    for id in ids {
        let stock = value::stock_of(tx, *id, company)?;
        tx.assign(product::MODEL, *id, "stock_value", stock.value)?;
    }
    Ok(())
}

fn check_tracking(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_tracked = tx.text(product::TEMPLATE, *id, "tracking")? != "none";
        if is_tracked && !tx.flag(product::TEMPLATE, *id, "is_stocked")? {
            return Err(refuse("재고를 관리하는 상품만 번호로 추적할 수 있습니다."));
        }
    }
    Ok(())
}

/// Quantities that were noted would change their meaning.
fn keep_counted(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.find(moves::MODEL, of_template(*id))?.is_some() {
            let name = tx.label(product::TEMPLATE, *id)?;
            return Err(refuse(&format!(
                "'{name}'은(는) 입출고가 있어 단위, 종류, 재고 관리를 바꿀 수 없습니다. 새 상품을 만드십시오."
            )));
        }
    }
    Ok(())
}

fn keep_tracking(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let open = of_template(*id).and(field("state").is_in(state::OPEN));
        if tx.find(quant::MODEL, of_template(*id))?.is_some()
            || tx.find(moves::MODEL, open)?.is_some()
        {
            return Err(refuse(
                "재고나 끝나지 않은 입출고가 있는 상품의 추적 방법은 바꿀 수 없습니다.",
            ));
        }
    }
    Ok(())
}

fn of_template(id: i64) -> Domain {
    field("product_id.template_id").eq(id)
}

/// The stock was valued with the old cost, so a new one needs an entry for the difference.
fn keep_cost(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let cost = tx.dec(product::MODEL, *id, "cost")?;
        let mut valued = Vec::new();
        for company in tx.page("res.company", &Query::new(Domain::All).archived())? {
            let Some(last) = value::last(tx, *id, company)? else {
                continue;
            };
            if tx.dec(value::MODEL, last, "quantity_after")? != Dec::ZERO {
                valued.push(tx.dec(value::MODEL, last, "cost")?);
            }
        }
        if !valued.is_empty() && !valued.contains(&cost) {
            return Err(refuse(
                "재고가 있는 상품의 '원가'는 직접 바꿀 수 없습니다. '원가 조정'을 쓰십시오.",
            ));
        }
    }
    Ok(())
}

/// Without a new cost it asks for one.
fn revalue(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let [id] = ids else {
        return Err(refuse("한 상품씩 조정하십시오."));
    };
    if !args.has("cost") {
        return Ok(Outcome::Dialog {
            name: "stock.revalue".to_string(),
            args: Vals::new(),
        });
    }
    let today = tx.today();
    value::revalue(tx, *id, args.dec("cost")?, today, &args.text("note"))?;
    Ok(Outcome::Notice("원가를 조정했습니다.".to_string()))
}

fn show_stock(_tx: &mut Tx, ids: &[i64], _args: &Vals) -> Res<Outcome> {
    Ok(Outcome::OpenList {
        model: quant::MODEL.to_string(),
        domain: field("product_id").is_in(ids.to_vec()),
        title: "재고 위치".to_string(),
    })
}

fn show_lines(_tx: &mut Tx, ids: &[i64], _args: &Vals) -> Res<Outcome> {
    Ok(Outcome::OpenList {
        model: line::MODEL.to_string(),
        domain: field("product_id").is_in(ids.to_vec()),
        title: "입출고 내역".to_string(),
    })
}
