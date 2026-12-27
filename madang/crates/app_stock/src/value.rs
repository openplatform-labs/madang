//! What the stock is worth, at moving average cost. Every line that brings goods in from outside or sends them out makes
//! one entry; goods that only change their place make none. For each product and company, the sum of `total` is the value
//! of what is there.

use crate::{MANAGER, moves, must, refuse, transfer};
use app_base::{currency, limit, product};
use mbase::{Date, Dec, Res, Round};
use mcalc::cost::{self, Stock};
use mkernel::*;

pub const MODEL: &str = "stock.value";

const KINDS: [(&str, &str); 4] = [
    ("supplier", "매입"),
    ("customer", "매출"),
    ("loss", "재고 조정"),
    ("revalue", "원가 조정"),
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "재고 금액 내역")
        .field(
            "kind",
            choice("구분", &KINDS)
                .required()
                .indexed()
                .help("물건이 온 곳이나 간 곳입니다."),
        )
        .field(
            "move_id",
            many2one("입출고 품목", moves::MODEL).on_delete_restrict(),
        )
        .field("product_id", many2one("상품", product::MODEL).required())
        .field("company_id", many2one("회사", "res.company").required())
        .field(
            "currency_id",
            related("통화", "company_id.currency_id").stored(),
        )
        .field("date", date("날짜").required().indexed())
        .field("quantity", decimal("수량"))
        .field("amount", money("금액", "currency_id"))
        .field(
            "correction",
            money("차이", "currency_id")
                .help("재고 금액에 넣지 않고 바로 비용으로 돌리는 금액입니다."),
        )
        .field(
            "total",
            money("재고 금액 변동", "currency_id")
                .compute(total, &["amount", "correction"])
                .stored(),
        )
        .field("quantity_after", decimal("남은 수량"))
        .field("value_after", money("남은 금액", "currency_id"))
        .field("cost", decimal("평균 원가").shown_digits(2))
        .field("note", text("사유"))
        .field(
            "transfer_id",
            many2one("입출고", transfer::MODEL)
                .compute(transfer_of, &["move_id.transfer_id"])
                .stored(),
        )
        .field(
            "partner_id",
            related("거래처", "move_id.partner_id").stored(),
        )
        .field(
            "category_id",
            related("분류", "product_id.category_id").stored(),
        )
        .field("unit_id", related("단위", "product_id.unit_id"))
        .field("label", related("이름", "product_id.label").stored())
        .title("label")
        .order("date desc, id desc")
        .search_by(&["product_id.label", "product_id.barcode", "transfer_id.name"])
        .constraint(&["amount", "correction"], check_size)
        .permit(MANAGER, "r", Domain::All)
        .restrict("r", in_my_companies())
        .done()?;
    b.extend(moves::MODEL)
        .field(
            "value_ids",
            one2many("재고 금액", MODEL, "move_id").groups(&[MANAGER]),
        )
        .done()?;
    b.extend(transfer::MODEL)
        .field(
            "value_ids",
            one2many("재고 금액", MODEL, "transfer_id").groups(&[MANAGER]),
        )
        .done()
}

/// Says in the fields of a planned line, such as `plan::Want::set`, what its goods cost in all, in the currency of the
/// company. It is for goods that come in from outside and weren't bought. Nothing is allowed too, which is not the same
/// as leaving it out: then they cost what the others cost on average. The line has to be completed as a whole. A return
/// of it is worth its part of this.
pub fn give(vals: &mut Vals, amount: Dec) {
    vals.put("is_amount_given", true);
    vals.put("given_amount", amount);
}

/// Quantity, value and average cost of a product that a company has, after all entries so far.
pub fn stock_of(tx: &mut Tx, product: i64, company: i64) -> Res<Stock> {
    tx.sudo(|tx| {
        let cost = tx.dec(product::MODEL, product, "cost")?;
        let Some(last) = last(tx, product, company)? else {
            return Ok(Stock {
                quantity: Dec::ZERO,
                value: Dec::ZERO,
                cost,
            });
        };
        let quantity = tx.dec(MODEL, last, "quantity_after")?;
        Ok(Stock {
            quantity,
            value: tx.dec(MODEL, last, "value_after")?,
            cost: if quantity.is_zero() {
                cost
            } else {
                tx.dec(MODEL, last, "cost")?
            },
        })
    })
}

pub(crate) fn last(tx: &mut Tx, product: i64, company: i64) -> Res<Option<i64>> {
    let own = field("product_id")
        .eq(product)
        .and(field("company_id").eq(company));
    let newest = Query::new(own).order("id desc").page(0, 1);
    Ok(tx.page(MODEL, &newest)?.first().copied())
}

struct Change {
    quantity: Dec,
    amount: Dec,
    correction: Dec,
    after: Stock,
}

/// Values a line that is done.
pub(crate) fn enter(tx: &mut Tx, id: i64, date: Date) -> Res<()> {
    let from_stock = moves::is_counted(tx, id, "source_id")?;
    let to_stock = moves::is_counted(tx, id, "target_id")?;
    let given = given_amount(tx, id)?;
    if given.is_some() && (from_stock || !to_stock) {
        return Err(refuse(
            "금액은 밖에서 재고로 들어오는 품목에만 정할 수 있습니다. 상품의 '재고 관리'와 출발 위치를 확인하십시오.",
        ));
    }
    if from_stock == to_stock {
        return Ok(());
    }
    let product = must(tx.link(moves::MODEL, id, "product_id")?, "상품")?;
    let company = must(tx.link(moves::MODEL, id, "company_id")?, "회사")?;
    let quantity = tx.dec(moves::MODEL, id, "done")?;
    let step = tx.in_company(Some(company), |tx| {
        let own = currency::of_company(tx)?;
        currency::step(tx, own)
    })?;
    let stock = stock_of(tx, product, company)?;
    let returned = amount_before(tx, id, quantity, step)?;
    let change = if to_stock {
        let amount = match (returned, given) {
            (Some(amount), _) => amount,
            (None, Some(amount)) => whole_amount(tx, id, quantity, amount, step)?,
            (None, None) => usual_amount(tx, id, quantity, &stock, step)?,
        };
        let received = cost::receive(&stock, quantity, amount, step)?;
        Change {
            quantity,
            amount,
            correction: received.correction,
            after: received.stock,
        }
    } else {
        let issued = cost::issue(&stock, quantity, step)?;
        let amount = returned.unwrap_or(issued.value);
        Change {
            quantity: quantity.neg()?,
            amount: amount.neg()?,
            correction: issued.value.sub(amount)?,
            after: issued.stock,
        }
    };
    let outside = if to_stock { "source_id" } else { "target_id" };
    let kind = tx.text(moves::MODEL, id, &format!("{outside}.kind"))?;
    let vals = vals! { "move_id" => id, "kind" => kind, "date" => date };
    write(tx, product, company, &change, vals)
}

/// What another module says that the goods of the line cost in all.
fn given_amount(tx: &mut Tx, id: i64) -> Res<Option<Dec>> {
    if !tx.flag(moves::MODEL, id, "is_amount_given")? {
        return Ok(None);
    }
    Ok(Some(tx.dec(moves::MODEL, id, "given_amount")?))
}

/// The amount is for the line as it was planned, so it says nothing about a part of it.
fn whole_amount(tx: &mut Tx, id: i64, quantity: Dec, amount: Dec, step: Dec) -> Res<Dec> {
    if quantity != tx.dec(moves::MODEL, id, "needed")? {
        return Err(refuse(
            "금액이 정해진 품목은 계획한 수량 그대로 완료해야 합니다.",
        ));
    }
    if amount.is_negative() || amount.round_step(step, Round::HalfUp)? != amount {
        return Err(refuse(
            "'정한 금액'은 0보다 작을 수 없고 회사 통화의 단위에 맞아야 합니다.",
        ));
    }
    Ok(amount)
}

/// Goods that we buy cost what the line says, all others what they cost on average.
fn usual_amount(tx: &mut Tx, id: i64, quantity: Dec, stock: &Stock, step: Dec) -> Res<Dec> {
    let is_bought = tx.text(moves::MODEL, id, "source_id.kind")? == "supplier";
    let cost = if is_bought {
        tx.dec(moves::MODEL, id, "unit_cost")?
    } else {
        stock.cost
    };
    quantity.mul(cost)?.round_step(step, Round::HalfUp)
}

/// What goods that go back were worth when they came or went, so that sending everything back leaves nothing behind.
fn amount_before(tx: &mut Tx, id: i64, quantity: Dec, step: Dec) -> Res<Option<Dec>> {
    let Some(first) = tx.link(moves::MODEL, id, "return_of_id")? else {
        return Ok(None);
    };
    let entries = tx.search(MODEL, field("move_id").eq(first))?;
    let whole = tx.sum(MODEL, &entries, "quantity")?.abs()?;
    if whole.is_zero() {
        return Ok(None);
    }
    let amount = tx.sum(MODEL, &entries, "amount")?.abs()?;
    let back = field("move_id.return_of_id").eq(first);
    let back = tx.search(MODEL, back)?;
    let before = tx.sum(MODEL, &back, "quantity")?.abs()?;
    let valued = tx.sum(MODEL, &back, "amount")?.abs()?;
    let all = amount
        .mul_div(before.add(quantity)?, whole)?
        .round_step(step, Round::HalfUp)?;
    Ok(Some(all.sub(valued)?))
}

fn write(tx: &mut Tx, product: i64, company: i64, change: &Change, mut vals: Vals) -> Res<()> {
    let after = &change.after;
    vals.put("product_id", product);
    vals.put("company_id", company);
    vals.put("quantity", change.quantity);
    vals.put("amount", change.amount);
    vals.put("correction", change.correction);
    vals.put("quantity_after", after.quantity);
    vals.put("value_after", after.value);
    vals.put("cost", after.cost);
    tx.create(MODEL, vals)?;
    if tx.dec(product::MODEL, product, "cost")? != after.cost {
        tx.set(product::MODEL, product, "cost", after.cost)?;
    }
    Ok(())
}

/// Sets the average cost of what the current company has. The difference is an expense or, if negative, an income.
pub fn revalue(tx: &mut Tx, product: i64, cost: Dec, date: Date, note: &str) -> Res<()> {
    crate::work(tx, |tx| {
        let company = must(tx.company(), "회사")?;
        if cost.is_negative() {
            return Err(refuse("'새 원가'는 0보다 작을 수 없습니다."));
        }
        let stock = stock_of(tx, product, company)?;
        if stock.quantity.is_zero() {
            return tx.set(product::MODEL, product, "cost", cost);
        }
        let own = currency::of_company(tx)?;
        let step = currency::step(tx, own)?;
        let value = stock.quantity.mul(cost)?.round_step(step, Round::HalfUp)?;
        let change = Change {
            quantity: Dec::ZERO,
            amount: Dec::ZERO,
            correction: stock.value.sub(value)?,
            after: Stock {
                quantity: stock.quantity,
                value,
                cost,
            },
        };
        let vals = vals! { "kind" => "revalue", "date" => date, "note" => note };
        write(tx, product, company, &change, vals)
    })
}

/// What the stock of the current company was worth at the end of a day.
pub fn value_at(tx: &mut Tx, date: Date) -> Res<Dec> {
    let company = tx.company();
    let until = field("company_id").eq(company).and(field("date").le(date));
    let groups = tx.sudo(|tx| tx.group(MODEL, until, &[], &["total"]))?;
    let mut sum = Dec::ZERO;
    for group in groups {
        sum = Dec::sum(&[sum, Dec::sum(&group.sums)?])?;
    }
    Ok(sum)
}

/// Nobody types what a return is worth, and goods can always go back.
fn check_size(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.link(MODEL, *id, "move_id.return_of_id")?.is_none() {
            limit::check_sums(tx, MODEL, *id, &["amount", "correction"])?;
        }
    }
    Ok(())
}

fn total(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let amount = tx.dec(MODEL, *id, "amount")?;
        let total = amount.sub(tx.dec(MODEL, *id, "correction")?)?;
        tx.assign(MODEL, *id, "total", total)?;
    }
    Ok(())
}

fn transfer_of(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let transfer = tx.link(MODEL, *id, "move_id.transfer_id")?;
        tx.assign(MODEL, *id, "transfer_id", transfer)?;
    }
    Ok(())
}
