//! Material that leaves the warehouse for a project. Until then it is stock, and from then on it is what the work costs.
//! The site is a place outside, like a customer, and the other side of what goes there is an account of its own.

use crate::axis::OF;
use crate::{OWNER, USER, element, job, must, refuse};
use app_account::account;
use app_base::product;
use app_stock::transfer::{self, Kind};
use app_stock::{location, moves, plan, value, warehouse};
use app_valuation::COUNTER;
use mbase::{Dec, Error, Res};
use mkernel::*;
use mui::AskedRow;
use std::collections::BTreeMap;

const PLACE: &str = "job.site";
const ACCOUNT: &str = "job.account/cost";
/// The kind of the place, and that of the changes of the stock that go there.
const KIND: &str = "job";

/// Where the material of all projects goes.
pub fn place(tx: &Tx) -> Res<i64> {
    tx.xid(PLACE)
}

/// "프로젝트 원가", which takes the value of that material.
pub fn account(tx: &Tx) -> Res<i64> {
    tx.xid(ACCOUNT)
}

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    for model in [location::MODEL, value::MODEL] {
        b.extend(model)
            .change("kind", |kind| kind.add_options(&[(KIND, "프로젝트")]))
            .done()?;
    }
    b.extend(moves::MODEL)
        .on_create(set_account)
        .on_change(&["source_id", "target_id"], set_account)
        .constraint(
            &[OF, "state", "source_id.kind", "target_id.kind"],
            check_element,
        )
        .done()?;
    b.extend(warehouse::MODEL)
        .permit(USER, "r", Domain::All)
        .done()?;
    b.extend(job::MODEL)
        .action(
            Action::new("issue", "자재 투입", issue)
                .visible_when(field("state").eq(job::OPEN))
                .groups(&[OWNER]),
        )
        .done()
}

pub(crate) fn seed(tx: &mut Tx) -> Res<()> {
    let vals = vals! { "name" => "프로젝트 현장", "kind" => KIND, "company_id" => Value::Null };
    tx.seed(PLACE, location::MODEL, vals)?;
    if tx.xid(ACCOUNT).is_ok() {
        return Ok(());
    }
    let vals = vals! {
        "code" => free_code(tx)?,
        "name" => "프로젝트 원가",
        "type" => "cost_of_sales",
        "company_id" => Value::Null,
    };
    tx.seed(ACCOUNT, account::MODEL, vals)?;
    Ok(())
}

/// The company may have given the first one to an account of its own.
fn free_code(tx: &mut Tx) -> Res<String> {
    for code in 5050..5100 {
        let code = code.to_string();
        let taken = Query::new(field("code").eq(code.as_str())).archived();
        if tx.page(account::MODEL, &taken)?.is_empty() {
            return Ok(code);
        }
    }
    Err(refuse(
        "프로젝트 원가의 계정과목을 만들 번호가 없습니다. 5050에서 5099 사이의 번호 하나를 비워 주십시오.",
    ))
}

fn is_at_site(tx: &mut Tx, id: i64) -> Res<bool> {
    Ok(tx.text(moves::MODEL, id, "target_id.kind")? == KIND
        || tx.text(moves::MODEL, id, "source_id.kind")? == KIND)
}

fn set_account(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let own = account(tx)?;
    for id in ids {
        let now = tx.link(moves::MODEL, *id, COUNTER)?;
        let is_at_site = is_at_site(tx, *id)?;
        if is_at_site && now.is_none() {
            tx.set(moves::MODEL, *id, COUNTER, own)?;
        } else if !is_at_site && now == Some(own) {
            tx.set(moves::MODEL, *id, COUNTER, Value::Null)?;
        }
    }
    Ok(())
}

/// What goes to no element would be a cost of nobody.
fn check_element(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let state = tx.text(moves::MODEL, *id, "state")?;
        if matches!(state.as_str(), "draft" | "cancelled")
            || tx.link(moves::MODEL, *id, OF)?.is_some()
            || !is_at_site(tx, *id)?
        {
            continue;
        }
        let name = tx.text(moves::MODEL, *id, "product_id.full_name")?;
        return Err(Error::Invalid(format!(
            "프로젝트 현장으로 오가는 품목에는 '작업'을 골라야 합니다: {name}"
        )));
    }
    Ok(())
}

/// Some of a product that was bought for an element and is still in the warehouse.
struct Stuff {
    /// A line that brought some of it. It stands for the element and the product in the dialog.
    source: i64,
    element: i64,
    product: i64,
    left: Dec,
}

/// What came for the elements of a project and has neither gone nor is about to go.
fn waiting(tx: &mut Tx, job: i64) -> Res<Vec<Stuff>> {
    let mut found: BTreeMap<(i64, i64), (Option<i64>, Dec)> = BTreeMap::new();
    for element in tx.links(job::MODEL, job, "element_ids")? {
        for id in tx.links(element::MODEL, element, "move_ids")? {
            if !tx.flag(moves::MODEL, id, "product_id.is_stocked")? {
                continue;
            }
            let product = must(tx.link(moves::MODEL, id, "product_id")?, "상품")?;
            let comes = !tx.flag(moves::MODEL, id, "source_id.is_counted")?;
            let goes = !tx.flag(moves::MODEL, id, "target_id.is_counted")?;
            let state = tx.text(moves::MODEL, id, "state")?;
            let change = match state.as_str() {
                "cancelled" | "draft" => continue,
                "done" if comes == goes => continue,
                "done" if comes => tx.dec(moves::MODEL, id, "done")?,
                "done" => tx.dec(moves::MODEL, id, "done")?.neg()?,
                _ if goes && !comes => tx.dec(moves::MODEL, id, "needed")?.neg()?,
                _ => continue,
            };
            let own = found.entry((element, product)).or_default();
            own.1 = own.1.add(change)?;
            if own.0.is_none() && change.is_positive() {
                own.0 = Some(id);
            }
        }
    }
    let mut all = Vec::new();
    for ((element, product), (source, left)) in found {
        if let Some(source) = source
            && left.is_positive()
        {
            all.push(Stuff {
                source,
                element,
                product,
                left,
            });
        }
    }
    Ok(all)
}

/// The dialog, filled with all that waits.
pub(crate) fn rows(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    let [job] = ids else {
        return Ok(Vals::new());
    };
    check_led(tx, *job)?;
    tx.sudo(|tx| {
        let mut rows = Vec::new();
        for stuff in waiting(tx, *job)? {
            let number = tx.text(element::MODEL, stuff.element, "number")?;
            let name = tx.text(element::MODEL, stuff.element, "name")?;
            let product = tx.text(product::MODEL, stuff.product, "full_name")?;
            let unit = tx.link_label(product::MODEL, stuff.product, "unit_id")?;
            let cells = vals! {
                "element" => format!("{number} {name}"),
                "product" => format!("{product} (남은 {} {unit})", stuff.left.shown()),
                "quantity" => stuff.left,
            };
            rows.push(AskedRow::new(stuff.source, cells).cmd());
        }
        let company = must(tx.link(job::MODEL, *job, "company_id")?, "회사")?;
        let warehouse = warehouse::of_company(tx, company)?;
        Ok(vals! { "rows" => rows, "warehouse_id" => Value::Ref(warehouse) })
    })
}

/// Whoever only works on a project may read it, but its stock is for those in charge.
fn check_led(tx: &mut Tx, job: i64) -> Res<()> {
    if tx.may_record(job::MODEL, job, Access::Update)? {
        return Ok(());
    }
    Err(refuse("이 프로젝트의 자재를 투입할 권한이 없습니다."))
}

/// Plans a transfer to the site. The warehouse completes it, and then it is a cost.
fn issue(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let [job] = ids else {
        return Err(refuse("한 건씩 투입하십시오."));
    };
    check_led(tx, *job)?;
    if !args.has("rows") {
        return Ok(Outcome::Dialog {
            name: "job.issue".to_string(),
            args: Vals::new(),
        });
    }
    let warehouse = args.link("warehouse_id")?;
    if !tx.may_record(warehouse::MODEL, warehouse, Access::Read)? {
        return Err(refuse("이 창고를 쓸 권한이 없습니다."));
    }
    let mut parts = Vec::new();
    for row in args.rows("rows") {
        if !row.value("quantity").is_empty() {
            parts.push((row.int("id")?, row.dec("quantity")?));
        }
    }
    let made = tx.sudo(|tx| send(tx, *job, warehouse, &parts))?;
    if tx.may_record(transfer::MODEL, made, Access::Read)? {
        return Ok(Outcome::open(transfer::MODEL, made));
    }
    let name = tx.sudo(|tx| tx.text(transfer::MODEL, made, "name"))?;
    Ok(Outcome::Notice(format!(
        "창고에 {name}을(를) 부탁했습니다."
    )))
}

fn send(tx: &mut Tx, job: i64, warehouse: i64, parts: &[(i64, Dec)]) -> Res<i64> {
    if tx.link(warehouse::MODEL, warehouse, "company_id")?
        != tx.link(job::MODEL, job, "company_id")?
    {
        return Err(refuse("프로젝트와 회사가 다른 창고입니다."));
    }
    let stuff = waiting(tx, job)?;
    let mut wants = Vec::new();
    for (source, quantity) in parts {
        if quantity.is_zero() {
            continue;
        }
        let Some(own) = stuff.iter().find(|own| own.source == *source) else {
            return Err(refuse(
                "이 프로젝트에 남은 자재가 아닙니다. 다시 열어 주십시오.",
            ));
        };
        if quantity.is_negative() || *quantity > own.left {
            let name = tx.text(product::MODEL, own.product, "full_name")?;
            return Err(Error::Invalid(format!(
                "'{name}'은(는) {}까지 투입할 수 있습니다. 다른 재고를 쓰려면 창고에서 프로젝트 현장으로 출고를 적으십시오.",
                own.left.shown()
            )));
        }
        wants.push(plan::Want {
            product: own.product,
            quantity: *quantity,
            unit: must(tx.link(product::MODEL, own.product, "unit_id")?, "단위")?,
            set: vals! { OF => own.element },
        });
    }
    let plan = plan::Plan {
        kind: Kind::Out,
        warehouse,
        partner: tx.link(job::MODEL, job, "partner_id")?,
        date: tx.today(),
        origin: tx.text(job::MODEL, job, "code")?,
        set: vals! { "target_id" => place(tx)? },
        wants,
    };
    plan::create(tx, &plan)?.ok_or_else(|| refuse("투입할 수량을 적으십시오."))
}
