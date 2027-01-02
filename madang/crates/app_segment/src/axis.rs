//! The segment on the lines of documents, from the order to the ledger. Computations give it, and what is posted or moved
//! keeps it: the segment that a line had when it was posted is noted beside it, and every check compares the two.

use crate::find::{self, Found, READS};
use crate::{missing, refuse, segment, shift};
use app_account::entry::{self, LINE};
use app_purchase::{bill, line as purchase, receipt};
use app_stock::{moves, value};
use mbase::Res;
use mkernel::*;

/// The field with the segment on the lines of orders, transfers and entries.
pub const OF: &str = "segment_id";
pub(crate) const SALE_LINE: &str = app_sale::line::MODEL;
const SOLD: &str = "sale_line_id";

/// Everything that has `OF` and is a line of a document.
pub(crate) const LINES: [&str; 4] = [SALE_LINE, purchase::MODEL, moves::MODEL, LINE];

/// The segment that a posted line had when it was posted. Nobody sees it.
const SEALED: &str = "segment_sealed_id";

/// What an order, a transfer and an entry say about who and when. Later changes of it change no segment.
const ORDER_READS: [&str; 3] = ["order_id.company_id", "order_id.user_id", "create_uid"];

fn own() -> Field {
    many2one("부문", segment::MODEL)
        .on_delete_restrict()
        .check_company()
        .limit_to(field("is_leaf").eq(true))
        .stored()
        .editable()
        .recursive()
        .no_copy()
        .help("이 줄의 손익이 어느 부문의 것인지입니다. 다음 문서와 장부로 따라갑니다.")
}

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let of_order = ["product_id", app_job::OF];
    b.extend(SALE_LINE)
        .field(
            OF,
            own()
                .compute(of_sale, &of_order)
                .reads(&ORDER_READS)
                .reads(&READS),
        )
        .on_create(sale_added)
        .on_change(&of_order, wake_sale)
        .on_change(&[OF], sale_changed)
        .done()?;
    b.extend(purchase::MODEL)
        .field(
            OF,
            own()
                .compute(of_purchase, &of_order)
                .reads(&ORDER_READS)
                .reads(&READS),
        )
        .on_create(purchase_added)
        .on_change(&of_order, wake_purchase)
        .on_change(&[OF], purchase_changed)
        .done()?;
    b.extend(moves::MODEL)
        .field(
            OF,
            own()
                .compute(
                    of_moves,
                    &[
                        "product_id",
                        app_job::OF,
                        "return_of_id.segment_id",
                        "purchase_line_id.segment_id",
                        "sale_line_id.segment_id",
                    ],
                )
                .reads(&["company_id"])
                .reads(&READS)
                .readonly(),
        )
        .on_create(wake_moves)
        .on_change(&of_order, wake_moves)
        .on_change(&[OF], move_changed)
        .done()?;
    b.extend(LINE)
        .field(
            OF,
            own()
                .compute(
                    of_lines,
                    &[
                        "product_id",
                        app_job::OF,
                        "item_of",
                        "account_type",
                        "account_id",
                        "move_id.is_exchange",
                        "refund_of.segment_id",
                        "purchase_line_id.segment_id",
                        "sale_line_id.segment_id",
                        "gap_cost_line_id.segment_id",
                        "mirror_of_id.segment_id",
                        "move_id.stock_value_ids.move_id.segment_id",
                    ],
                )
                .reads(&["company_id", "date", "kind", "state", "balance"])
                .reads(&["create_uid", "mirror_of_id", shift::MOVED])
                .reads(&["move_id.stock_value_ids.move_id.return_of_id"])
                .reads(&READS),
        )
        .field(
            SEALED,
            many2one("전기할 때의 부문", segment::MODEL)
                .on_delete_restrict()
                .readonly()
                .no_copy()
                .groups(&[]),
        )
        .on_create(line_added)
        .on_change(&[OF], line_changed)
        .constraint(&[OF, SEALED, "state"], check_lines)
        .done()?;
    b.extend(entry::MODEL)
        .on_change(&["state"], entry_moved)
        .done()?;
    // Not `on_create`: that one runs before `app_valuation` has noted the entry.
    b.extend(value::MODEL)
        .on_change(&["entry_id"], value_booked)
        .done()
}

fn of_sale(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    of_order_lines(tx, SALE_LINE, ids)
}

fn of_purchase(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    of_order_lines(tx, purchase::MODEL, ids)
}

fn of_order_lines(tx: &mut Tx, model: &str, ids: &[i64]) -> Res<()> {
    for id in ids {
        let found = find::of_order_line(tx, model, *id)?;
        tx.assign(model, *id, OF, found.segment())?;
    }
    Ok(())
}

fn of_moves(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let found = find::of_move(tx, *id)?;
        tx.assign(moves::MODEL, *id, OF, found.segment())?;
    }
    Ok(())
}

fn of_lines(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        // What an entry moves from one segment to another is as it was written.
        if tx.link(LINE, *id, shift::MOVED)?.is_none() {
            let found = find::of_line(tx, *id)?;
            tx.assign(LINE, *id, OF, found.segment())?;
        }
    }
    Ok(())
}

/// A value is computed when somebody asks for it. These ask at once, before anything of the line can move or be posted:
/// later it would look as if the segment had changed after that.
fn wake(tx: &mut Tx, model: &str, ids: &[i64]) -> Res<()> {
    for id in ids {
        tx.link(model, *id, OF)?;
    }
    Ok(())
}

fn wake_sale(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    wake(tx, SALE_LINE, ids)
}

fn wake_purchase(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    wake(tx, purchase::MODEL, ids)
}

fn wake_moves(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    wake(tx, moves::MODEL, ids)
}

/// Whether a segment that somebody has put on a line may be there.
fn check_choice(tx: &mut Tx, own: Option<i64>, found: Found) -> Res<()> {
    if let Found::Fixed(wanted) = found {
        if own == wanted {
            return Ok(());
        }
        return Err(refuse(
            "이 줄의 '부문'은 프로젝트나 앞 문서를 따릅니다. 그곳에서 고치십시오.",
        ));
    }
    if let Some(own) = own
        && found != Found::Uncounted
        && !tx.flag(segment::MODEL, own, "active")?
    {
        return Err(refuse("보관한 부문은 새로 고를 수 없습니다."));
    }
    Ok(())
}

/// The fields by which the lines of transfers and of bills lead to a line of an order.
fn links_to(model: &str) -> (&'static str, &'static str) {
    if model == SALE_LINE {
        (SOLD, SOLD)
    } else {
        (receipt::LINK, bill::LINK)
    }
}

/// Whether anything of the line of an order has moved or was posted. From then on it stays where it is.
pub(crate) fn has_started(tx: &mut Tx, model: &str, id: i64) -> Res<bool> {
    let (by_move, by_item) = links_to(model);
    let went = field(by_move).eq(id).and(field("state").eq("done"));
    let booked = field(by_item).eq(id).and(field("state").eq("posted"));
    Ok(tx.count(moves::MODEL, went)? > 0 || tx.count(LINE, booked)? > 0)
}

fn sale_added(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    order_lines_added(tx, SALE_LINE, ids)
}

fn purchase_added(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    order_lines_added(tx, purchase::MODEL, ids)
}

fn order_lines_added(tx: &mut Tx, model: &str, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = tx.link(model, *id, OF)?;
        let found = find::of_order_line(tx, model, *id)?;
        check_choice(tx, own, found)?;
    }
    Ok(())
}

fn sale_changed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    order_lines_changed(tx, SALE_LINE, ids)
}

fn purchase_changed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    order_lines_changed(tx, purchase::MODEL, ids)
}

fn order_lines_changed(tx: &mut Tx, model: &str, ids: &[i64]) -> Res<()> {
    for id in ids {
        if has_started(tx, model, *id)? {
            return Err(refuse(
                "이미 입출고했거나 전기한 품목의 '부문'은 바꿀 수 없습니다. 장부의 부문은 거래 내역에서 '부문 옮기기'로 옮기십시오.",
            ));
        }
        let (by_move, by_item) = links_to(model);
        for (model, by) in [(moves::MODEL, by_move), (LINE, by_item)] {
            let open = tx.search(model, field(by).eq(*id))?;
            wake(tx, model, &open)?;
        }
    }
    order_lines_added(tx, model, ids)
}

fn move_changed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(moves::MODEL, *id, "state")? == "done" && !tx.is_new(moves::MODEL, *id)? {
            return Err(refuse("끝난 입출고의 '부문'은 바꿀 수 없습니다."));
        }
        let own = tx.link(moves::MODEL, *id, OF)?;
        let found = find::of_move(tx, *id)?;
        check_choice(tx, own, found)?;
    }
    Ok(())
}

fn line_added(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(LINE, *id, "state")? == "posted" {
            settle(tx, *id)?;
            seal(tx, *id, true)?;
            missing::check(tx, &[*id])?;
        } else {
            let own = tx.link(LINE, *id, OF)?;
            let found = find::of_line(tx, *id)?;
            check_choice(tx, own, found)?;
        }
    }
    Ok(())
}

/// For a posted line the constraint says it, by the difference from what was noted.
fn line_changed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(LINE, *id, "state")? != "posted" {
            let own = tx.link(LINE, *id, OF)?;
            let found = find::of_line(tx, *id)?;
            check_choice(tx, own, found)?;
        }
    }
    Ok(())
}

/// What the line is posted with. Its day, its project and the settings may be others than when it was written.
fn settle(tx: &mut Tx, id: i64) -> Res<()> {
    let own = tx.link(LINE, id, OF)?;
    let wanted = match find::of_line(tx, id)? {
        Found::Uncounted => None,
        Found::Fixed(segment) => segment,
        Found::Free(segment) => own.or(segment),
    };
    if own != wanted {
        tx.set(LINE, id, OF, wanted)?;
    }
    Ok(())
}

/// Only what posts an entry may call it.
fn seal(tx: &mut Tx, id: i64, is_posted: bool) -> Res<()> {
    let own = if is_posted {
        tx.link(LINE, id, OF)?
    } else {
        None
    };
    if tx.link(LINE, id, SEALED)? != own {
        tx.set(LINE, id, SEALED, own)?;
    }
    Ok(())
}

fn entry_moved(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_posted = tx.text(entry::MODEL, *id, "state")? == "posted";
        let lines = tx.links(entry::MODEL, *id, "line_ids")?;
        for line in &lines {
            if is_posted {
                settle(tx, *line)?;
            } else {
                shift::check_opened(tx, *line)?;
            }
            seal(tx, *line, is_posted)?;
        }
        if is_posted {
            missing::check(tx, &lines)?;
        }
    }
    Ok(())
}

/// Only now it is known what the entry is about.
fn value_booked(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let Some(entry) = tx.link(value::MODEL, *id, "entry_id")? else {
            continue;
        };
        for line in tx.links(entry::MODEL, entry, "line_ids")? {
            settle(tx, line)?;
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
                "전기한 전표의 '부문'은 바꿀 수 없습니다. 거래 내역에서 '부문 옮기기'로 옮기십시오.",
            ));
        }
    }
    Ok(())
}
