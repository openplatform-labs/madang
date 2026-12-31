//! What the work of a project costs: promised to vendors, waiting in the warehouse, and spent. There is one row for each
//! element and one for the whole project. The rows keep no amounts, for each of these is worked out from the documents.
//! They are a model of their own so that nobody who may see an element sees what it costs.

mod figures;

pub use figures::{Figures, figures, figures_on, is_cost};

use crate::axis::OF;
use crate::forecast::{self, Forecast};
use crate::{MANAGER, OWNER, element, job, kind, must, outlook, refuse};
use app_account::entry::LINE;
use app_purchase::line as purchase;
use mbase::{Dec, Res};
use mkernel::*;
use std::collections::BTreeMap;

pub const MODEL: &str = "job.cost";
/// The types of the accounts whose lines are a cost of the work.
pub const COSTS: [&str; 3] = ["cost_of_sales", "expense", "other_expense"];
/// Behind all elements.
const LAST: i64 = 1_000_000_000;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "작업별 실적")
        .field(
            "job_id",
            many2one("프로젝트", job::MODEL)
                .required()
                .readonly()
                .on_delete_cascade(),
        )
        .field(
            "element_id",
            many2one("작업", element::MODEL)
                .readonly()
                .on_delete_cascade()
                .help("비어 있으면 프로젝트 모두를 더한 것입니다."),
        )
        .field(
            "is_total",
            boolean("모두")
                .compute(is_total, &["element_id"])
                .stored(),
        )
        .field("number", related("번호", "element_id.number").stored())
        .field(
            "name",
            text("작업 이름")
                .compute(name, &["element_id.name"])
                .stored(),
        )
        .field(
            "kind_id",
            many2one("비목", kind::MODEL)
                .compute(kind_of, &["element_id.kind_id"])
                .stored(),
        )
        .field(
            "place",
            integer("차례")
                .compute(place, &["element_id.place"])
                .stored(),
        )
        .field("state", related("상태", "job_id.state").stored())
        .field("company_id", related("회사", "job_id.company_id").stored())
        .field(
            "currency_id",
            related("통화", "job_id.company_id.currency_id").stored(),
        )
        .field(
            "promised",
            money("약정", "currency_id")
                .help("확정한 발주에서 아직 오지 않은 금액입니다. 재고로 두는 물품은 받지 않은 것, 나머지는 전기한 청구서가 없는 것입니다."),
        )
        .field(
            "kept",
            money("확보한 자재", "currency_id")
                .help("이 작업의 몫으로 받아 아직 창고에 있는 자재입니다. 받은 단가로 셉니다."),
        )
        .field(
            "spent",
            money("실적", "currency_id")
                .help("전기한 전표에서 이 작업에 적힌 비용을 더한 것입니다."),
        )
        .field(
            "labour",
            money("투입 노무", "currency_id")
                .help("적은 시간에 직급의 표준 단가를 곱한 것입니다. 장부에는 없는 돈이라 실적과 나누어 보입니다."),
        )
        .field(
            "known",
            money("쓴 돈과 쓸 돈", "currency_id")
                .help("약정, 확보한 자재, 실적, 투입 노무를 더한 것입니다. 예산은 이것과 견줍니다."),
        )
        .field(
            "budget",
            money("예산", "currency_id")
                .help("승인한 실행예산과 그 변경을 더한 것입니다."),
        )
        .field(
            "left",
            money("남은 예산", "currency_id")
                .help("예산에서 약정, 확보한 자재, 실적, 투입 노무를 뺀 것입니다. 0보다 작으면 넘은 것입니다."),
        )
        .field(
            "is_over",
            boolean("예산 넘음")
                .help("이 작업이나 그 아래의 작업 하나라도 예산을 넘었습니다."),
        )
        .field(
            "percent",
            decimal("진척(%)")
                .digits(2)
                .help("여러 작업을 더한 줄은 예산으로 무게를 둔 평균입니다."),
        )
        .field(
            "earned",
            money("기성고", "currency_id")
                .help("예산에 진척을 곱한 것입니다. 한 만큼의 일에 들었어야 할 돈입니다."),
        )
        .field(
            "rest",
            money("남은 예상", "currency_id")
                .help("앞으로 더 들 돈입니다. 적지 않으면 예산에서 쓴 돈과 쓸 돈을 뺀 것이고, 진척이 100%이면 0입니다."),
        )
        .field("is_said", boolean("사람이 적은 예상"))
        // A number is never empty, so these say whether the numbers mean anything.
        .field(
            "is_weighed",
            boolean("진척을 셈할 수 있음").help("여러 작업을 더하려면 예산이 있어야 합니다."),
        )
        .field(
            "is_foreseen",
            boolean("예상할 수 있음")
                .help("작업마다 예산이 있거나 누가 남은 예상을 적었습니다."),
        )
        .field(
            "final",
            money("예상 완료 원가", "currency_id")
                .help("쓴 돈과 쓸 돈에 남은 예상을 더한 것입니다."),
        )
        .field(
            "contract",
            money("계약", "currency_id")
                .help("이 작업이 적힌 확정한 판매 주문의 금액입니다. 세금은 뺍니다."),
        )
        .field(
            "profit",
            money("예상 이익", "currency_id")
                .help("계약에서 예상 완료 원가를 뺀 것입니다."),
        )
        .field(
            "is_piece",
            boolean("맨 아래 작업").compute(is_piece, &["element_id.is_leaf"]),
        )
        .compute(
            &[
                "promised", "kept", "spent", "labour", "known", "budget", "left", "is_over",
                "percent", "earned", "rest", "is_said", "is_weighed", "is_foreseen", "final", "contract", "profit",
            ],
            fill,
            &[
                "job_id.element_ids.parent_id",
                "job_id.element_ids.purchase_line_ids.state",
                "job_id.element_ids.purchase_line_ids.book_untaxed",
                "job_id.element_ids.purchase_line_ids.to_receive",
                "job_id.element_ids.purchase_line_ids.received",
                "job_id.element_ids.purchase_line_ids.bill_item_ids.state",
                "job_id.element_ids.move_ids.value_ids.amount",
                "job_id.element_ids.entry_line_ids.state",
                "job_id.element_ids.entry_line_ids.balance",
                "job_id.budget_ids.state",
                "job_id.budget_ids.line_ids.amount",
                "job_id.element_ids.percent",
                "job_id.element_ids.time_ids.cost",
                "job_id.element_ids.outlook_ids.upto",
                "job_id.element_ids.outlook_ids.is_off",
                "job_id.element_ids.sale_line_ids.book_untaxed",
                "job_id.element_ids.sale_line_ids.order_id.state",
            ],
        )
        .field(
            "order_line_ids",
            many2many("발주 품목", purchase::MODEL).compute(orders_of, &["job_id.element_ids.purchase_line_ids"]),
        )
        .field(
            "cost_line_ids",
            many2many("실적을 이룬 전표", LINE).compute(entries_of, &["job_id.element_ids.entry_line_ids.state"]),
        )
        .title("name")
        .order("job_id desc, place, id")
        .search_by(&["name", "job_id.label"])
        .private_names()
        .action(
            Action::new("expect", "남은 예상 적기", expect_action)
                .read_only()
                .visible_when(
                    field("is_piece")
                        .eq(true)
                        .and(field("state").eq(job::OPEN)),
                )
                .groups(&[OWNER]),
        )
        .action(
            Action::new("reckon", "예산에서 셈하기", reckon_action)
                .read_only()
                .visible_when(
                    field("is_piece")
                        .eq(true)
                        .and(field("is_said").eq(true))
                        .and(field("state").eq(job::OPEN)),
                )
                .groups(&[OWNER]),
        )
        .permit(OWNER, "r", job::led_by_me("job_id.user_id"))
        .permit(MANAGER, "r", Domain::All)
        .restrict("crud", in_my_companies())
        .done()?;
    b.extend(job::MODEL)
        .field("cost_ids", one2many("작업별 실적", MODEL, "job_id"))
        // The way to the figures of the whole project. Whoever may not read that row sees nothing behind it.
        .field(
            "total_id",
            many2one("모두", MODEL)
                .compute(total_of, &["cost_ids.is_total"])
                .groups(&[OWNER]),
        )
        .on_create(add_total)
        .done()?;
    // A rule from the file of a module may read more than its user, so it must not read these at all.
    b.secret_model(MODEL);
    Ok(())
}

fn add_total(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        tx.create(MODEL, vals! { "job_id" => *id })?;
    }
    Ok(())
}

pub(crate) fn add_row(tx: &mut Tx, element: i64) -> Res<()> {
    let job = tx.link(element::MODEL, element, "job_id")?;
    tx.create(MODEL, vals! { "job_id" => job, "element_id" => element })?;
    Ok(())
}

fn total_of(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let total = field("job_id").eq(*id).and(field("is_total").eq(true));
        let total = tx.find(MODEL, total)?;
        tx.assign(job::MODEL, *id, "total_id", total)?;
    }
    Ok(())
}

fn is_piece(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_piece = match tx.link(MODEL, *id, "element_id")? {
            Some(element) => tx.flag(element::MODEL, element, "is_leaf")?,
            None => false,
        };
        tx.assign(MODEL, *id, "is_piece", is_piece)?;
    }
    Ok(())
}

fn expect_action(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let [id] = ids else {
        return Err(refuse("작업 하나를 고르십시오."));
    };
    if !args.has("rest") {
        return Ok(Outcome::Dialog {
            name: "job.expect".to_string(),
            args: Vals::new(),
        });
    }
    let element = must(tx.link(MODEL, *id, "element_id")?, "작업")?;
    let rest = args
        .dec("rest")
        .map_err(|_| refuse("'앞으로 더 들 돈'을 적으십시오."))?;
    outlook::say(tx, element, Some(rest), &args.text("note"))?;
    Ok(Outcome::Done)
}

fn reckon_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        let element = must(tx.link(MODEL, *id, "element_id")?, "작업")?;
        outlook::say(tx, element, None, "예산에서 셈하는 것으로 돌림")?;
    }
    Ok(Outcome::Done)
}

/// What the dialog starts with.
pub(crate) fn prefill(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    match ids {
        [id] => Ok(vals! { "rest" => tx.dec(MODEL, *id, "rest")? }),
        _ => Ok(Vals::new()),
    }
}

fn is_total(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_total = tx.link(MODEL, *id, "element_id")?.is_none();
        tx.assign(MODEL, *id, "is_total", is_total)?;
    }
    Ok(())
}

fn name(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let name = match tx.link(MODEL, *id, "element_id")? {
            Some(_) => tx.text(MODEL, *id, "element_id.name")?,
            None => "모두".to_string(),
        };
        tx.assign(MODEL, *id, "name", name)?;
    }
    Ok(())
}

fn kind_of(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let kind = tx.link(MODEL, *id, "element_id.kind_id")?;
        tx.assign(MODEL, *id, "kind_id", kind)?;
    }
    Ok(())
}

fn place(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let place = match tx.link(MODEL, *id, "element_id")? {
            Some(_) => tx.int(MODEL, *id, "element_id.place")?,
            None => LAST,
        };
        tx.assign(MODEL, *id, "place", place)?;
    }
    Ok(())
}

/// The lowest elements that a row sums up.
fn leaves(tx: &mut Tx, id: i64) -> Res<Vec<i64>> {
    let own = match tx.link(MODEL, id, "element_id")? {
        Some(element) => field("id").child_of(element),
        None => field("job_id").eq(tx.link(MODEL, id, "job_id")?),
    };
    let own = Query::new(own.and(field("is_leaf").eq(true))).archived();
    tx.page(element::MODEL, &own)
}

fn fill(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let mut known: BTreeMap<i64, Forecast> = BTreeMap::new();
    for id in ids {
        let job = must(tx.link(MODEL, *id, "job_id")?, "프로젝트")?;
        let step = forecast::step_of(tx, job)?;
        let mut parts = Vec::new();
        for element in leaves(tx, *id)? {
            let own = match known.get(&element) {
                Some(own) => *own,
                None => forecast::forecast(tx, element, None, step)?,
            };
            known.insert(element, own);
            parts.push(own);
        }
        let all = forecast::together(&parts)?;
        let is_total = tx.link(MODEL, *id, "element_id")?.is_none();
        for (name, value) in told(&all, is_total)? {
            tx.assign(MODEL, *id, name, value)?;
        }
        tx.assign(MODEL, *id, "is_said", all.is_said)?;
        tx.assign(MODEL, *id, "is_over", all.is_over)?;
    }
    Ok(())
}

/// The figures by the names of their fields, here and in the records of a day. What nobody can say is zero, and
/// `is_weighed` and `is_foreseen` tell it.
pub(crate) fn told(all: &Forecast, is_total: bool) -> Res<[(&'static str, Value); 15]> {
    let known = all.known.all()?;
    // Without a budget nothing is left of one.
    let left = all
        .budget
        .map_or(Ok(Dec::ZERO), |budget| budget.sub(known))?;
    // An element may be named by a contract that pays for others too.
    let profit = if is_total { all.profit()? } else { None };
    Ok([
        ("budget", Value::from(all.budget.unwrap_or_default())),
        ("promised", Value::from(all.known.promised)),
        ("kept", Value::from(all.known.kept)),
        ("spent", Value::from(all.known.spent)),
        ("labour", Value::from(all.known.labour)),
        ("known", Value::from(known)),
        ("left", Value::from(left)),
        ("percent", Value::from(all.percent)),
        ("earned", Value::from(all.earned)),
        ("rest", Value::from(all.rest)),
        ("final", Value::from(all.end()?)),
        ("is_weighed", Value::from(all.percent.is_some())),
        ("is_foreseen", Value::from(all.rest.is_some())),
        ("contract", Value::from(all.contract)),
        ("profit", Value::from(profit)),
    ])
}

fn orders_of(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = field(OF)
            .is_in(leaves(tx, *id)?)
            .and(field("state").eq("confirmed"));
        let lines = tx.search(purchase::MODEL, own)?;
        tx.assign(MODEL, *id, "order_line_ids", lines)?;
    }
    Ok(())
}

fn entries_of(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = is_cost().and(field(OF).is_in(leaves(tx, *id)?));
        let lines = tx.page(LINE, &Query::new(own).order("date, id"))?;
        tx.assign(MODEL, *id, "cost_line_ids", lines)?;
    }
    Ok(())
}
