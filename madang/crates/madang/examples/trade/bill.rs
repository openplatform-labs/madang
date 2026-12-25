//! Bills for an order: for all of it, or for a part before it goes out.

use crate::order::{self, CLERK, refuse};
use mbase::{Dec, Res};
use mcalc::money;
use mkernel::*;

pub const MODEL: &str = "trade.bill";

pub fn register(b: &mut Builder) -> Res<()> {
    b.sequence(Sequence::new(MODEL, "청구서", "B{yy}{month}-"));
    b.model(MODEL, "청구서")
        .field("name", text("번호").readonly().no_copy().numbered(MODEL))
        .field("order_id", many2one("주문", order::MODEL).required())
        .field(
            "partner_id",
            related("거래처", "order_id.partner_id").stored(),
        )
        .field("date", date("청구일").required().default(today()))
        .field("due", date("지급 기한"))
        .field(
            "currency_id",
            related("통화", "order_id.currency_id").stored(),
        )
        .field("total", money("청구액", "currency_id"))
        .field(
            "state",
            choice("상태", &[("open", "미수"), ("paid", "입금")])
                .default("open")
                .readonly()
                .tracked(),
        )
        .order("date desc, id desc")
        .action(
            Action::new("pay", "입금 확인", pay)
                .visible_when(field("state").eq("open"))
                .ask("입금을 확인했습니까?"),
        )
        .permit(CLERK, "cru", field("order_id").allows(Access::Read))
        .done()?;
    b.extend(order::MODEL)
        .field("bill_ids", one2many("청구서", MODEL, "order_id"))
        .field("billed", money("청구한 금액", "currency_id").stored())
        .field("unbilled", money("청구할 금액", "currency_id").stored())
        .compute(
            &["billed", "unbilled"],
            billed,
            &["total", "bill_ids.total"],
        )
        .done()
}

fn billed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let bills = tx.links(order::MODEL, *id, "bill_ids")?;
        let billed = tx.sum(MODEL, &bills, "total")?;
        let rest = tx.dec(order::MODEL, *id, "total")?.sub(billed)?;
        tx.assign(order::MODEL, *id, "billed", billed)?;
        tx.assign(order::MODEL, *id, "unbilled", rest)?;
    }
    Ok(())
}

/// What the dialog starts with.
pub fn rest_of(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    let mut vals = Vals::new();
    if let [id] = ids {
        let has_bills = !tx.links(order::MODEL, *id, "bill_ids")?.is_empty();
        vals.put("part", if has_bills { "rest" } else { "percent" });
        vals.put("percent", 30);
    }
    Ok(vals)
}

pub fn from_order(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let [id] = ids else {
        return refuse("한 건씩 청구하십시오.");
    };
    let rest = tx.dec(order::MODEL, *id, "unbilled")?;
    let total = if args.text("part") == "percent" {
        let Ok(percent) = args.dec("percent") else {
            return refuse("'비율(%)'을 적으십시오.");
        };
        let whole = tx.dec(order::MODEL, *id, "total")?;
        let currency = tx.link(order::MODEL, *id, "currency_id")?.unwrap_or(0);
        let step = app_base::currency::step(tx, currency)?;
        money::percent_of(whole, percent, step)?
    } else {
        rest
    };
    if rest <= Dec::ZERO {
        return refuse("청구할 금액이 남아 있지 않습니다.");
    }
    if total <= Dec::ZERO || total > rest {
        return refuse("남은 금액보다 많거나 0입니다. '비율(%)'을 고치십시오.");
    }
    let bill = vals! { "order_id" => *id, "total" => total, "due" => args.value("due") };
    let bill = tx.create(MODEL, bill)?;
    Ok(Outcome::open(MODEL, bill))
}

/// The order is done when everything is billed and paid.
fn pay(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.write(MODEL, ids, vals! { "state" => "paid" })?;
    for id in ids {
        let Some(order) = tx.link(MODEL, *id, "order_id")? else {
            continue;
        };
        let open = field("order_id").eq(order).and(field("state").eq("open"));
        let rest = tx.dec(order::MODEL, order, "unbilled")?;
        if rest == Dec::ZERO && tx.count(MODEL, open)? == 0 {
            tx.set(order::MODEL, order, "state", "done")?;
        }
    }
    Ok(Outcome::Done)
}
