//! Which element a line of a document is for, from the order to the ledger. A line that comes from another one is always
//! for the same element, and where one says so, the others follow. What is posted or moved stays where it is.

use crate::{MANAGER, OWNER, element, job, refuse};
use app_account::entry::{self, LINE};
use app_purchase::{bill, gap, line as purchase, order, receipt};
use app_stock::{moves, value};
use mbase::Res;
use mkernel::*;

/// The field with the element on the lines of orders, transfers and entries.
pub const OF: &str = "job_element_id";
pub(crate) const SALE_LINE: &str = app_sale::line::MODEL;
const SALE_ORDER: &str = app_sale::order::MODEL;
const SOLD: &str = "sale_line_id";

/// The element that a posted line had when it was posted. The books seal what they know of an entry, and this is not
/// among it. Nobody sees it.
const SEALED: &str = "job_sealed_id";

/// What a line of an entry may come from, by the fields that lead there.
const ENTRY_SOURCES: [&str; 6] = [
    "refund_of",
    bill::LINK,
    SOLD,
    "gap_line_id",
    gap::COST,
    "mirror_of_id",
];
/// The same for a line of a transfer.
const MOVE_SOURCES: [&str; 3] = ["return_of_id", receipt::LINK, SOLD];

fn element() -> Field {
    many2one("작업", element::MODEL)
        .on_delete_restrict()
        .check_company()
        .limit_to(field("is_leaf").eq(true))
        .help("이 줄이 어느 프로젝트의 어느 작업에 드는지입니다. 다음 문서와 장부로 따라갑니다.")
}

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(purchase::MODEL)
        .field(OF, element().no_copy())
        .on_create(purchase_added)
        .on_change(&[OF], purchase_changed)
        .permit(OWNER, "r", led())
        .permit(MANAGER, "r", any())
        .done()?;
    b.extend(SALE_LINE)
        .field(OF, element().no_copy())
        .on_create(sale_added)
        .on_change(&[OF], sale_changed)
        .compute(&["is_claimed"], is_claimed, &[OF, "invoice_rule"])
        .done()?;
    b.extend(order::MODEL)
        .on_change(&["state"], purchase_confirmed)
        .done()?;
    b.extend(SALE_ORDER)
        .on_change(&["state"], sale_confirmed)
        .done()?;
    b.extend(moves::MODEL)
        .field(OF, element().carried())
        .on_create(move_added)
        .on_change(&MOVE_SOURCES, move_follows)
        .on_change(&[OF], move_changed)
        .on_change(&["state"], move_went)
        .constraint(
            &[
                OF,
                "return_of_id.job_element_id",
                "purchase_line_id.job_element_id",
                "sale_line_id.job_element_id",
            ],
            check_moves,
        )
        .permit(OWNER, "r", led())
        .permit(MANAGER, "r", any())
        .done()?;
    b.extend(LINE)
        .field(OF, element().carried())
        .field(
            SEALED,
            many2one("전기할 때의 작업", element::MODEL)
                .on_delete_restrict()
                .readonly()
                .no_copy()
                .groups(&[]),
        )
        .on_create(line_added)
        .on_change(&ENTRY_SOURCES, line_follows)
        .on_change(&[OF], line_changed)
        .constraint(
            &[
                OF,
                SEALED,
                "state",
                "refund_of.job_element_id",
                "purchase_line_id.job_element_id",
                "sale_line_id.job_element_id",
                "gap_line_id.job_element_id",
                "gap_cost_line_id.job_element_id",
                "mirror_of_id.job_element_id",
                "move_id.stock_value_ids.move_id.job_element_id",
            ],
            check_lines,
        )
        .permit(OWNER, "r", led())
        .permit(MANAGER, "r", any())
        .done()?;
    b.extend(entry::MODEL)
        .on_change(&["state"], entry_moved)
        .done()?;
    // Not `on_create`: that one runs before `app_valuation` has noted the entry.
    b.extend(value::MODEL)
        .on_change(&["entry_id"], value_booked)
        .done()?;
    element::register_sides(b)
}

/// What `claim` makes the lines of its turns of. Until then `app_sale` says that nobody claims anything.
fn is_claimed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_claimed =
            tx.link(SALE_LINE, *id, OF)?.is_some() && app_sale::line::is_by_amount(tx, *id)?;
        tx.assign(SALE_LINE, *id, "is_claimed", is_claimed)?;
    }
    Ok(())
}

/// The lines of documents of the projects that the user is in charge of.
pub(crate) fn led() -> Domain {
    job::led_by_me("job_element_id.job_id.user_id").and(in_my_companies())
}

pub(crate) fn any() -> Domain {
    field(OF).is_set().and(in_my_companies())
}

/// A finished project takes nothing new. What follows from its own documents still comes.
fn check_open(tx: &mut Tx, element: Option<i64>) -> Res<()> {
    let Some(element) = element else {
        return Ok(());
    };
    if tx.text(element::MODEL, element, "job_id.state")? == job::DONE {
        return Err(refuse(
            "준공한 프로젝트의 '작업'은 고를 수 없습니다. 다른 작업을 고르거나 프로젝트를 다시 여십시오.",
        ));
    }
    Ok(())
}

/// The element of whatever the record comes from, or `None` if it comes from nothing and may have any.
fn wanted(tx: &mut Tx, model: &str, id: i64, sources: &[&str]) -> Res<Option<Option<i64>>> {
    for by in sources {
        if tx.link(model, id, by)?.is_some() {
            return Ok(Some(tx.link(model, id, &format!("{by}.{OF}"))?));
        }
    }
    Ok(None)
}

fn wanted_of_move(tx: &mut Tx, id: i64) -> Res<Option<Option<i64>>> {
    wanted(tx, moves::MODEL, id, &MOVE_SOURCES)
}

fn wanted_of_line(tx: &mut Tx, id: i64) -> Res<Option<Option<i64>>> {
    let found = wanted(tx, LINE, id, &ENTRY_SOURCES)?;
    if found.is_some() {
        return Ok(found);
    }
    let values = tx.links(LINE, id, "move_id.stock_value_ids")?;
    let Some(value) = values.first() else {
        return Ok(None);
    };
    // The value of the stock itself belongs to no project.
    if tx.link(LINE, id, "stock_product_id")?.is_some() {
        return Ok(Some(None));
    }
    let own = tx.link(value::MODEL, *value, &format!("move_id.{OF}"))?;
    Ok(Some(own))
}

/// Gives the record the element of what it comes from. The result says whether it comes from anything.
fn follow(tx: &mut Tx, model: &str, id: i64, wanted: Option<Option<i64>>) -> Res<bool> {
    let Some(wanted) = wanted else {
        return Ok(false);
    };
    if tx.link(model, id, OF)? != wanted {
        tx.set(model, id, OF, wanted)?;
    }
    Ok(true)
}

fn purchase_added(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    order_line_added(tx, purchase::MODEL, ids)
}

fn sale_added(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    order_line_added(tx, SALE_LINE, ids)
}

fn order_line_added(tx: &mut Tx, model: &str, ids: &[i64]) -> Res<()> {
    for id in ids {
        let element = tx.link(model, *id, OF)?;
        check_open(tx, element)?;
    }
    Ok(())
}

fn purchase_changed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    order_line_changed(tx, purchase::MODEL, receipt::LINK, bill::LINK, ids)
}

fn sale_changed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    order_line_changed(tx, SALE_LINE, SOLD, SOLD, ids)
}

/// Another element is fine until something has come, gone or was posted. What is still open goes along.
fn order_line_changed(
    tx: &mut Tx,
    model: &str,
    by_move: &str,
    by_item: &str,
    ids: &[i64],
) -> Res<()> {
    for id in ids {
        let element = tx.link(model, *id, OF)?;
        check_open(tx, element)?;
        let moved = tx.search(moves::MODEL, field(by_move).eq(*id))?;
        let items = tx.search(LINE, field(by_item).eq(*id))?;
        for (model, own, last) in [(moves::MODEL, &moved, "done"), (LINE, &items, "posted")] {
            for own in own {
                if tx.text(model, *own, "state")? == last {
                    return Err(refuse(
                        "이미 입출고했거나 전기한 품목의 '작업'은 바꿀 수 없습니다.",
                    ));
                }
            }
        }
        tx.write(moves::MODEL, &moved, vals! { OF => element })?;
        tx.write(LINE, &items, vals! { OF => element })?;
    }
    Ok(())
}

fn purchase_confirmed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    order_confirmed(tx, order::MODEL, purchase::MODEL, ids)
}

fn sale_confirmed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    order_confirmed(tx, SALE_ORDER, SALE_LINE, ids)
}

/// The project may have ended since the draft was written.
fn order_confirmed(tx: &mut Tx, order: &str, line: &str, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(order, *id, "state")? != "confirmed" {
            continue;
        }
        for own in tx.links(order, *id, "line_ids")? {
            let element = tx.link(line, own, OF)?;
            check_open(tx, element)?;
        }
    }
    Ok(())
}

fn move_added(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let wanted = wanted_of_move(tx, *id)?;
        if !follow(tx, moves::MODEL, *id, wanted)? {
            let element = tx.link(moves::MODEL, *id, OF)?;
            check_open(tx, element)?;
        }
    }
    Ok(())
}

fn move_follows(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let wanted = wanted_of_move(tx, *id)?;
        follow(tx, moves::MODEL, *id, wanted)?;
    }
    Ok(())
}

fn move_changed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(moves::MODEL, *id, "state")? == "done" && !tx.is_new(moves::MODEL, *id)? {
            return Err(refuse(
                "끝난 입출고의 '작업'은 바꿀 수 없습니다. 반품하고 새로 적으십시오.",
            ));
        }
        if wanted_of_move(tx, *id)?.is_none() {
            let element = tx.link(moves::MODEL, *id, OF)?;
            check_open(tx, element)?;
        }
    }
    Ok(())
}

fn move_went(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(moves::MODEL, *id, "state")? == "done" && wanted_of_move(tx, *id)?.is_none() {
            let element = tx.link(moves::MODEL, *id, OF)?;
            check_open(tx, element)?;
        }
    }
    Ok(())
}

fn check_moves(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = tx.link(moves::MODEL, *id, OF)?;
        for by in MOVE_SOURCES {
            check_same(tx, moves::MODEL, *id, by, own)?;
        }
    }
    Ok(())
}

fn check_same(tx: &mut Tx, model: &str, id: i64, by: &str, own: Option<i64>) -> Res<()> {
    if tx.link(model, id, by)?.is_some() && tx.link(model, id, &format!("{by}.{OF}"))? != own {
        return Err(refuse(
            "'작업'이 이 줄이 나온 문서와 다릅니다. 주문이나 발주의 품목에서 고치십시오.",
        ));
    }
    Ok(())
}

fn line_added(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let wanted = wanted_of_line(tx, *id)?;
        let is_posted = tx.text(LINE, *id, "state")? == "posted";
        if !follow(tx, LINE, *id, wanted)? {
            let element = tx.link(LINE, *id, OF)?;
            check_open(tx, element)?;
        }
        seal(tx, *id, is_posted)?;
    }
    Ok(())
}

fn line_follows(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(LINE, *id, "state")? != "posted" {
            let wanted = wanted_of_line(tx, *id)?;
            follow(tx, LINE, *id, wanted)?;
        }
    }
    Ok(())
}

fn line_changed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if wanted_of_line(tx, *id)?.is_none() {
            let element = tx.link(LINE, *id, OF)?;
            check_open(tx, element)?;
        }
    }
    Ok(())
}

/// Notes what a posted line stands on. Only what posts an entry may call it: the constraint tells everything else that
/// changes the element by the difference.
fn seal(tx: &mut Tx, id: i64, is_posted: bool) -> Res<()> {
    let element = if is_posted {
        tx.link(LINE, id, OF)?
    } else {
        None
    };
    if tx.link(LINE, id, SEALED)? != element {
        tx.set(LINE, id, SEALED, element)?;
    }
    Ok(())
}

fn entry_moved(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_posted = tx.text(entry::MODEL, *id, "state")? == "posted";
        for line in tx.links(entry::MODEL, *id, "line_ids")? {
            let element = tx.link(LINE, line, OF)?;
            if is_posted && element.is_some() && wanted_of_line(tx, line)?.is_none() {
                check_open(tx, element)?;
            }
            seal(tx, line, is_posted)?;
        }
    }
    Ok(())
}

/// The other side of what left or entered the stock belongs to the element of the transfer.
fn value_booked(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let Some(entry) = tx.link(value::MODEL, *id, "entry_id")? else {
            continue;
        };
        for line in tx.links(entry::MODEL, entry, "line_ids")? {
            let wanted = wanted_of_line(tx, line)?;
            follow(tx, LINE, line, wanted)?;
            seal(tx, line, true)?;
        }
    }
    Ok(())
}

fn check_lines(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = tx.link(LINE, *id, OF)?;
        let sealed = tx.link(LINE, *id, SEALED)?;
        let is_posted = tx.text(LINE, *id, "state")? == "posted";
        if sealed != own.filter(|_| is_posted) {
            return Err(refuse(
                "전기한 전표의 '작업'은 바꿀 수 없습니다. 초안으로 되돌리거나 환불·역분개를 하십시오.",
            ));
        }
        for by in ENTRY_SOURCES {
            check_same(tx, LINE, *id, by, own)?;
        }
        if let Some(wanted) = wanted_of_line(tx, *id)?
            && wanted != own
        {
            return Err(refuse("재고 전표의 '작업'이 입출고와 다릅니다."));
        }
    }
    Ok(())
}
