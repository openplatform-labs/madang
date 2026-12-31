//! What the work of a project costs: promised to vendors, waiting in the warehouse, and spent. There is one row for each
//! element and one for the whole project. The rows keep no amounts, for each of these is worked out from the documents.
//! They are a model of their own so that nobody who may see an element sees what it costs.

use crate::axis::OF;
use crate::{MANAGER, OWNER, budget, element, job, kind};
use app_account::entry::LINE;
use app_purchase::line as purchase;
use app_stock::{moves, value};
use mbase::{Dec, Res};
use mkernel::*;
use std::collections::BTreeMap;

pub const MODEL: &str = "job.cost";
/// The types of the accounts whose lines are a cost of the work.
pub const COSTS: [&str; 3] = ["cost_of_sales", "expense", "other_expense"];
/// Behind all elements.
const LAST: i64 = 1_000_000_000;

/// All of it without tax and in the currency of the company.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Figures {
    /// Ordered, but neither here nor billed: `app_purchase::line::promised`.
    pub promised: Dec,
    /// Bought for the element and still in the warehouse, at the price for which it came.
    pub kept: Dec,
    /// The posted lines of the ledger on accounts for costs.
    pub spent: Dec,
}

impl Figures {
    pub fn all(&self) -> Res<Dec> {
        self.promised.add(self.kept)?.add(self.spent)
    }

    fn add(&self, other: &Figures) -> Res<Figures> {
        Ok(Figures {
            promised: self.promised.add(other.promised)?,
            kept: self.kept.add(other.kept)?,
            spent: self.spent.add(other.spent)?,
        })
    }
}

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
            "known",
            money("약정 + 확보 + 실적", "currency_id"),
        )
        .field(
            "budget",
            money("예산", "currency_id")
                .help("승인한 실행예산과 그 변경을 더한 것입니다."),
        )
        .field(
            "left",
            money("남은 예산", "currency_id")
                .help("예산에서 약정, 확보한 자재, 실적을 뺀 것입니다. 0보다 작으면 넘은 것입니다."),
        )
        .field(
            "is_over",
            boolean("예산 넘음")
                .help("이 작업이나 그 아래의 작업 하나라도 예산을 넘었습니다."),
        )
        .compute(
            &["promised", "kept", "spent", "known", "budget", "left", "is_over"],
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
        .permit(OWNER, "r", job::led_by_me("job_id.user_id"))
        .permit(MANAGER, "r", Domain::All)
        .restrict("crud", in_my_companies())
        .done()?;
    b.extend(job::MODEL)
        .field("cost_ids", one2many("작업별 실적", MODEL, "job_id"))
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
    let mut known: BTreeMap<i64, (Figures, Option<Dec>)> = BTreeMap::new();
    for id in ids {
        let (mut sum, mut may) = (Figures::default(), None);
        let mut is_over = false;
        for element in leaves(tx, *id)? {
            let (own, budget) = match known.get(&element) {
                Some(own) => *own,
                None => (figures(tx, element)?, budget::of(tx, element)?),
            };
            known.insert(element, (own, budget));
            sum = sum.add(&own)?;
            if let Some(budget) = budget {
                may = Some(may.unwrap_or(Dec::ZERO).add(budget)?);
                is_over |= own.all()? > budget;
            }
        }
        let all = sum.all()?;
        tx.assign(MODEL, *id, "promised", sum.promised)?;
        tx.assign(MODEL, *id, "kept", sum.kept)?;
        tx.assign(MODEL, *id, "spent", sum.spent)?;
        tx.assign(MODEL, *id, "known", all)?;
        // Without a budget nothing is left of one, and nothing exceeds it.
        let left = may.map_or(Ok(Dec::ZERO), |may| may.sub(all))?;
        tx.assign(MODEL, *id, "budget", may.unwrap_or(Dec::ZERO))?;
        tx.assign(MODEL, *id, "left", left)?;
        tx.assign(MODEL, *id, "is_over", is_over)?;
    }
    Ok(())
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

/// The lines of the ledger that are costs, of a project or not.
pub fn is_cost() -> Domain {
    field("state")
        .eq("posted")
        .and(field("account_type").is_in(COSTS))
}

/// What one of the lowest elements costs. Runs without the rights of the user, so whoever shows it has to ask
/// for these first: `tx.may_record` of its row in `job.cost`.
pub fn figures(tx: &mut Tx, element: i64) -> Res<Figures> {
    tx.sudo(|tx| {
        let mut promised = Dec::ZERO;
        for line in tx.search(purchase::MODEL, field(OF).eq(element))? {
            promised = promised.add(purchase::promised(tx, line)?)?;
        }
        let lines = tx.search(LINE, is_cost().and(field(OF).eq(element)))?;
        Ok(Figures {
            promised,
            kept: kept(tx, element)?,
            spent: tx.sum(LINE, &lines, "balance")?,
        })
    })
}

/// What came, and what of it is gone.
#[derive(Default)]
struct Stock {
    came: Dec,
    worth: Dec,
    gone: Dec,
}

fn kept(tx: &mut Tx, element: i64) -> Res<Dec> {
    let mut stock: BTreeMap<i64, Stock> = BTreeMap::new();
    for own in tx.search(moves::MODEL, field(OF).eq(element))? {
        for id in tx.links(moves::MODEL, own, "value_ids")? {
            let Some(product) = tx.link(value::MODEL, id, "product_id")? else {
                continue;
            };
            let quantity = tx.dec(value::MODEL, id, "quantity")?;
            let own = stock.entry(product).or_default();
            if tx.text(value::MODEL, id, "kind")? == "supplier" {
                own.came = own.came.add(quantity)?;
                own.worth = own.worth.add(tx.dec(value::MODEL, id, "amount")?)?;
            } else {
                own.gone = own.gone.sub(quantity)?;
            }
        }
    }
    let mut kept = Dec::ZERO;
    for own in stock.values() {
        // More may have gone than came for it: the rest was in the warehouse before.
        let left = own.came.sub(own.gone.max(Dec::ZERO))?;
        if left.is_positive() && own.came.is_positive() {
            kept = kept.add(own.worth.mul_div(left, own.came)?)?;
        }
    }
    Ok(kept)
}
