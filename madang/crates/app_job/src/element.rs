//! The pieces that the work of a project is split into. Documents stand on the lowest ones only, and the others are
//! their sums.

use crate::axis::{self, OF};
use crate::{
    MANAGER, OWNER, USER, WRITERS, budget, cost, job, kind, must, outlook, progress, refuse,
    schedule, time,
};
use app_account::entry::LINE as ENTRY_LINE;
use app_purchase::line as purchase;
use app_stock::moves;
use mbase::{Error, Res};
use mkernel::*;
use std::collections::{BTreeMap, BTreeSet};

pub const MODEL: &str = "job.element";
/// The field of `sale.order.line` and the others that leads here has this other side.
const SIDES: [(&str, &str, &str); 4] = [
    ("sale_line_ids", "판매 품목", axis::SALE_LINE),
    ("purchase_line_ids", "발주 품목", purchase::MODEL),
    ("move_ids", "입출고 품목", moves::MODEL),
    ("entry_line_ids", "전표 줄", ENTRY_LINE),
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let mut model = b
        .model(MODEL, "작업")
        .field(
            "job_id",
            many2one("프로젝트", job::MODEL)
                .required()
                .on_delete_cascade(),
        )
        .field(
            "parent_id",
            many2one("상위 작업", MODEL)
                .on_delete_restrict()
                .limit_to(field("job_id").eq(this("job_id")))
                .help("비워 두면 맨 위의 작업입니다. 위 작업의 금액은 아래 작업을 더한 것입니다."),
        )
        .field("child_ids", one2many("하위 작업", MODEL, "parent_id"))
        .field("sequence", integer("순서").default(10))
        .field("name", text("작업").required())
        .field(
            "kind_id",
            many2one("비목", kind::MODEL).on_delete_restrict(),
        )
        .field("number", text("번호").stored())
        .field("place", integer("차례").stored())
        .compute(
            &["number", "place"],
            number,
            &[
                "job_id.element_ids.parent_id",
                "job_id.element_ids.sequence",
            ],
        )
        .field("level", integer("깊이").compute(level, &["number"]))
        .field(
            "is_leaf",
            boolean("맨 아래 작업")
                .compute(is_leaf, &["child_ids"])
                .stored(),
        )
        .field(
            "is_sum",
            boolean("하위 작업 있음").compute(is_sum, &["is_leaf"]),
        )
        .field("company_id", related("회사", "job_id.company_id").stored())
        // A finished project is not on offer any more. What stands on it stays there.
        .field(
            "active",
            boolean("진행 중")
                .compute(is_active, &["job_id.state"])
                .stored(),
        )
        .field(
            "label",
            text("작업 이름")
                .compute(label, &["number", "name", "job_id.label"])
                .stored(),
        )
        .title("label")
        .order("job_id desc, place, id")
        .search_by(&["number", "name", "job_id.label"])
        .parent("parent_id")
        .logged()
        .private_names()
        .on_create(added)
        .on_change(&["parent_id"], keep_leaves)
        .on_change(&["job_id"], keep_job)
        .permit(USER, "r", field("job_id").allows(Access::Read))
        .permit(OWNER, "crud", job::led_by_me("job_id.user_id"))
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies());
    for group in WRITERS {
        model = model.permit(group, "r", field("job_id").allows(Access::Read));
    }
    model.done()?;
    b.extend(job::MODEL)
        .field("element_ids", one2many("작업", MODEL, "job_id"))
        .done()
}

/// Once the lines of the documents lead here.
pub(crate) fn register_sides(b: &mut Builder) -> Res<()> {
    let mut model = b.extend(MODEL);
    for (name, label, other) in SIDES {
        model = model.field(name, one2many(label, other, OF));
    }
    model.done()
}

/// "1.2.3" and the place in the whole list, for all elements of a project at once.
fn number(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let mut jobs = BTreeSet::new();
    let mut left: BTreeSet<i64> = ids.iter().copied().collect();
    for id in ids {
        jobs.extend(tx.link(MODEL, *id, "job_id")?);
    }
    for job in jobs {
        let mut below: BTreeMap<Option<i64>, Vec<(i64, i64)>> = BTreeMap::new();
        for id in tx.links(job::MODEL, job, "element_ids")? {
            let parent = tx.link(MODEL, id, "parent_id")?;
            let sequence = tx.int(MODEL, id, "sequence")?;
            below.entry(parent).or_default().push((sequence, id));
        }
        for children in below.values_mut() {
            children.sort_unstable();
        }
        // A stack, so that a deep tree is no problem. The last one on it comes next.
        let mut open: Vec<(i64, String)> = Vec::new();
        push(&mut open, &below, None, "");
        let mut place = 0i64;
        while let Some((id, number)) = open.pop() {
            place = place.saturating_add(1);
            tx.assign(MODEL, id, "number", number.as_str())?;
            tx.assign(MODEL, id, "place", place)?;
            left.remove(&id);
            push(&mut open, &below, Some(id), &number);
        }
    }
    // Without a project yet, or in a circle, which is about to be refused.
    for id in left {
        tx.assign(MODEL, id, "number", "")?;
        tx.assign(MODEL, id, "place", 0)?;
    }
    Ok(())
}

/// 1 at the top.
fn level(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let level = tx.text(MODEL, *id, "number")?.split('.').count();
        tx.assign(MODEL, *id, "level", level)?;
    }
    Ok(())
}

fn push(
    open: &mut Vec<(i64, String)>,
    below: &BTreeMap<Option<i64>, Vec<(i64, i64)>>,
    parent: Option<i64>,
    number: &str,
) {
    let children = below.get(&parent).map_or(&[][..], Vec::as_slice);
    for (place, (_, id)) in children.iter().enumerate().rev() {
        let own = place.saturating_add(1);
        open.push((
            *id,
            if number.is_empty() {
                own.to_string()
            } else {
                format!("{number}.{own}")
            },
        ));
    }
}

fn is_leaf(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_leaf = tx.links(MODEL, *id, "child_ids")?.is_empty();
        tx.assign(MODEL, *id, "is_leaf", is_leaf)?;
    }
    Ok(())
}

fn is_sum(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_leaf = tx.flag(MODEL, *id, "is_leaf")?;
        tx.assign(MODEL, *id, "is_sum", !is_leaf)?;
    }
    Ok(())
}

fn is_active(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_open = tx.text(MODEL, *id, "job_id.state")? != job::DONE;
        tx.assign(MODEL, *id, "active", is_open)?;
    }
    Ok(())
}

fn label(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let number = tx.text(MODEL, *id, "number")?;
        let name = tx.text(MODEL, *id, "name")?;
        let job = tx.text(MODEL, *id, "job_id.label")?;
        tx.assign(MODEL, *id, "label", format!("{job} · {number} {name}"))?;
    }
    Ok(())
}

fn added(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    keep_leaves(tx, ids)?;
    for id in ids {
        cost::add_row(tx, *id)?;
    }
    Ok(())
}

/// For `Builder::take_tallies`: what somebody finishes there becomes progress.
pub(crate) fn check_joins(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        check_part(tx, *id, "일을 이을")?;
    }
    Ok(())
}

/// More people see an element than work on it: whoever writes orders has to be able to choose one.
pub(crate) fn check_part(tx: &mut Tx, id: i64, what: &str) -> Res<()> {
    let job = tx.sudo(|tx| tx.link(MODEL, id, "job_id"))?;
    if job::has_part(tx, must(job, "프로젝트")?)? {
        return Ok(());
    }
    Err(Error::Access(format!(
        "이 수주 작업에는 {what} 수 없습니다. 그 수주 프로젝트의 책임자나 함께 하는 사람만 할 수 있습니다."
    )))
}

/// Whether anything stands on it: a line of a document, a budget, progress, hours, or what comes before it.
pub(crate) fn is_used(tx: &mut Tx, id: i64) -> Res<bool> {
    for (_, _, model) in SIDES {
        let own = Query::new(field(OF).eq(id)).archived().page(0, 1);
        if !tx.page(model, &own)?.is_empty() {
            return Ok(true);
        }
    }
    Ok(budget::names(tx, id)?
        || progress::names(tx, id)?
        || progress::counted(tx, id)?.1 > 0
        || schedule::names(tx, id)?
        || time::names(tx, id)?
        || tx.count(outlook::MODEL, field("element_id").eq(id))? > 0)
}

/// What stands on an element would be neither its own nor that of one below.
fn keep_leaves(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if let Some(parent) = tx.link(MODEL, *id, "parent_id")?
            && is_used(tx, parent)?
        {
            let name = tx.text(MODEL, parent, "name")?;
            return Err(Error::Invalid(format!(
                "'{name}'에는 이미 문서, 예산, 진척, 시간, 팀의 일이나 앞뒤 작업이 있어 그 아래에 작업을 둘 수 없습니다. 나란한 작업을 더하십시오."
            )));
        }
    }
    Ok(())
}

fn keep_job(_: &mut Tx, _: &[i64]) -> Res<()> {
    Err(refuse("작업을 다른 프로젝트로 옮길 수 없습니다."))
}
