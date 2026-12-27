//! What rules from the files of modules may call. They name what goes where, and the stock and the ledger follow as for
//! any other transfer.

use crate::transfer::Kind;
use crate::{complete, location, moves, plan, refuse, transfer, value, warehouse};
use app_base::{product, unit};
use mbase::{Dec, Res, Round};
use mkernel::*;

/// `app_valuation` adds the account of the other side to it.
pub const TRANSFER: &str = "stock.transfer";
const COST: &str = "stock.cost";
/// With less the average cost of a large amount would not fit a number.
const LEAST: &str = "0.001";

pub(crate) fn register(b: &mut Builder) {
    let link = |model: &str| ArgKind::Link(model.to_string());
    let line = vec![
        Arg::new("product", link(product::MODEL)).required(),
        Arg::new("quantity", ArgKind::Number).required(),
        Arg::new("unit", link(unit::MODEL)).required(),
        Arg::new("amount", ArgKind::Amount),
    ];
    let models = vec![transfer::MODEL.to_string(), moves::MODEL.to_string()];
    b.offer(Offer {
        name: TRANSFER.to_string(),
        ways: vec!["out".to_string(), "in".to_string()],
        args: vec![
            Arg::new("warehouse", link(warehouse::MODEL)).required(),
            Arg::new("place", ArgKind::Seed(location::MODEL.to_string())).required(),
            Arg::new("origin", ArgKind::Text),
            Arg::new("set", ArgKind::Fields(models)),
            Arg::new("lines", ArgKind::Rows(line)).required(),
        ],
        gives: Gives::Link(transfer::MODEL.to_string()),
        run: move_goods,
    });
    b.offer(Offer {
        name: COST.to_string(),
        ways: Vec::new(),
        args: vec![
            Arg::new("", ArgKind::Links(transfer::MODEL.to_string()))
                .key("transfers")
                .required(),
        ],
        gives: Gives::Hidden,
        run: cost_of,
    });
    // Whether something has a journal entry tells whether it was worth anything.
    b.secret_model(value::MODEL);
    b.secret(moves::MODEL, &["unit_cost", "given_amount"]);
    for model in [product::MODEL, product::TEMPLATE] {
        b.secret(model, &["cost", "stock_value"]);
    }
}

/// Makes a transfer and completes it today, with exactly the quantities that were given.
fn move_goods(tx: &mut Tx, module: &str, args: &Vals) -> Res<Value> {
    let warehouse = args.link("warehouse")?;
    if !tx.may_record(warehouse::MODEL, warehouse, Access::Read)? {
        return Err(refuse("이 창고를 쓸 권한이 없습니다."));
    }
    let place = args.link("place")?;
    if !is_of(tx, module, place)? {
        return Err(refuse("모듈이 심은 위치만 쓸 수 있습니다."));
    }
    let (kind, outside) = match args.text("way").as_str() {
        "in" => (Kind::In, "source_id"),
        _ => (Kind::Out, "target_id"),
    };
    let mut set = vals! { outside => place };
    let mut each = Vals::new();
    for (name, value) in args.iter() {
        if !["way", "warehouse", "place", "origin", "set", "lines"].contains(&name.as_str()) {
            each.put(name, value.clone());
        }
    }
    for given in args.rows("set") {
        for (name, value) in given.iter() {
            if tx.registry().field(transfer::MODEL, name).is_ok() {
                set.put(name, value.clone());
            }
            if tx.registry().field(moves::MODEL, name).is_ok() {
                each.put(name, value.clone());
            }
        }
    }
    let mut wants = Vec::new();
    let step = tx.sudo(|tx| {
        tx.dec(
            warehouse::MODEL,
            warehouse,
            "company_id.currency_id.rounding",
        )
    })?;
    for row in args.rows("lines") {
        let mut set = each.clone();
        let quantity = row.dec("quantity")?;
        if row.has("amount") {
            // A refusal would tell something about an amount that the user must not see.
            let amount = row.dec("amount")?.round_step(step, Round::HalfUp)?;
            value::give(&mut set, amount);
            if quantity < Dec::parse(LEAST)? {
                return Err(refuse(
                    "금액을 정하는 품목의 수량은 0.001 이상이어야 합니다.",
                ));
            }
        }
        if !quantity.is_positive() {
            return Err(refuse("'수량'은 0보다 커야 합니다."));
        }
        wants.push(plan::Want {
            product: row.link("product")?,
            quantity,
            unit: row.link("unit")?,
            set,
        });
    }
    let plan = plan::Plan {
        kind,
        warehouse,
        partner: None,
        date: tx.today(),
        origin: args.text("origin"),
        set,
        wants,
    };
    crate::work(tx, |tx| {
        let made = plan::create(tx, &plan)?.ok_or_else(|| refuse("입출고할 품목이 없습니다."))?;
        complete::complete(tx, made, plan.date)?;
        check_whole(tx, made, &plan.wants)?;
        Ok(Value::Ref(made))
    })
}

/// Services are left out of a plan, and a unit may be too coarse for a quantity. Whoever counts on this has to know.
fn check_whole(tx: &mut Tx, made: i64, wants: &[plan::Want]) -> Res<()> {
    let made = tx.links(transfer::MODEL, made, "move_ids")?;
    if made.len() != wants.len() {
        return Err(refuse("재고로 옮길 수 없는 상품이 있습니다."));
    }
    for want in wants {
        let mut found = false;
        for id in &made {
            found = found
                || (tx.link(moves::MODEL, *id, "product_id")? == Some(want.product)
                    && done_in(tx, *id, want.unit)? == want.quantity);
        }
        if !found {
            return Err(refuse(
                "상품의 재고 단위로 나누어지지 않는 수량이 있습니다. '수량'을 고치십시오.",
            ));
        }
    }
    Ok(())
}

fn done_in(tx: &mut Tx, id: i64, unit: i64) -> Res<Dec> {
    let done = tx.dec(moves::MODEL, id, "done")?;
    match tx.link(moves::MODEL, id, "product_id.unit_id")? {
        Some(own) if own != unit => unit::convert(tx, done, own, unit, Round::HalfUp),
        _ => Ok(done),
    }
}

/// What the goods were worth that the module has sent out with these transfers.
fn cost_of(tx: &mut Tx, module: &str, args: &Vals) -> Res<Value> {
    let transfers = args.value("transfers");
    let ids = match transfers.as_ref_id() {
        Some(id) => vec![id],
        None => transfers.ids().to_vec(),
    };
    tx.sudo(|tx| {
        let mut sum = Dec::ZERO;
        for id in ids {
            let is_out = tx.text(transfer::MODEL, id, "kind")? == Kind::Out.code();
            let place = tx.link(transfer::MODEL, id, "target_id")?.unwrap_or(0);
            if !is_out || !is_of(tx, module, place)? {
                return Err(refuse("모듈이 내보낸 입출고의 금액만 볼 수 있습니다."));
            }
            let values = tx.links(transfer::MODEL, id, "value_ids")?;
            sum = sum.sub(tx.sum(value::MODEL, &values, "amount")?)?;
        }
        Ok(Value::Dec(sum))
    })
}

/// Whether the module has brought this place along.
fn is_of(tx: &mut Tx, module: &str, place: i64) -> Res<bool> {
    let own = field("model")
        .eq(location::MODEL)
        .and(field("res_id").eq(place))
        .and(field("name").starts_with(&format!("{module}.")));
    tx.sudo(|tx| Ok(tx.find("ir.xid", own)?.is_some()))
}
