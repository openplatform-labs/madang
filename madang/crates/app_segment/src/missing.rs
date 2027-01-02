//! Posted lines of the result that nobody gave a segment. They are in a list, and a company may refuse to post more of them.

use crate::axis::OF;
use crate::find::{self, Found, RESULT};
use crate::{settings, shift};
use app_account::entry::{self, LINE};
use app_account::settings::MODEL as SETTINGS;
use mbase::{Dec, Error, Res};
use mkernel::*;
use std::collections::BTreeSet;

pub(crate) const FACET: &str = "no_segment";
pub(crate) const TITLE: &str = "부문이 빠진 줄";

/// Those of all companies since they began with segments, as they stand by now. What was moved on is not missing any more,
/// and neither side of a move is a line of its own.
pub(crate) fn all(tx: &mut Tx) -> Res<Domain> {
    tx.sudo(|tx| {
        let mut begun = Domain::Nothing;
        for id in tx.search(SETTINGS, field(settings::SINCE).is_set())? {
            let company = tx.link(SETTINGS, id, "company_id")?;
            let since = tx.date(SETTINGS, id, settings::SINCE)?;
            if let (Some(company), Some(since)) = (company, since) {
                let own = field("company_id").eq(company);
                begun = begun.or(own.and(field("date").ge(since)));
            }
        }
        let open = field("state")
            .eq("posted")
            .and(field("account_type").is_in(RESULT))
            .and(field("balance").ne(Dec::ZERO))
            .and(field(OF).is_empty());
        let mut moved = BTreeSet::new();
        for out in tx.search(LINE, open.clone().and(field(shift::MOVED).is_set()))? {
            if let Some(line) = tx.link(LINE, out, shift::MOVED)?
                && shift::put(tx, line)?.is_some()
            {
                moved.insert(line);
            }
        }
        let moved: Vec<i64> = moved.into_iter().collect();
        Ok(begun
            .and(open)
            .and(field(shift::MOVED).is_empty())
            .and(field("mirror_of_id.segment_moved_id").is_empty())
            .and(field("id").not_in(moved)))
    })
}

/// Refuses what somebody writes without a segment, if the company wants it so. Money, goods and what takes back go on:
/// nobody could answer there, and the work would stand still.
pub(crate) fn check(tx: &mut Tx, lines: &[i64]) -> Res<()> {
    let mut wrong = Vec::new();
    for id in lines {
        if tx.link(LINE, *id, OF)?.is_none() && is_wrong(tx, *id)? {
            wrong.push(*id);
        }
    }
    let Some(id) = wrong.first() else {
        return Ok(());
    };
    let what = tx.text(LINE, *id, "what")?;
    let account = tx.link_label(LINE, *id, "account_id")?;
    let mut text = format!("'{what}'({account}) 줄에 '부문'이 없습니다.");
    let is_ordered = tx.link(LINE, *id, app_purchase::bill::LINK)?.is_some()
        || tx.link(LINE, *id, "sale_line_id")?.is_some();
    text.push_str(if is_ordered {
        " 주문이나 발주의 줄에서 정하고, 이미 입출고했으면 이 줄에서 고른 뒤 전기하십시오."
    } else {
        " 부문을 고른 뒤 전기하십시오."
    });
    if wrong.len() > 1 {
        text.push_str(&format!(" 이런 줄이 모두 {}개입니다.", wrong.len()));
    }
    Err(Error::Invalid(text))
}

fn is_wrong(tx: &mut Tx, id: i64) -> Res<bool> {
    let is_result = RESULT.contains(&tx.text(LINE, id, "account_type")?.as_str());
    if !is_result || tx.dec(LINE, id, "balance")?.is_zero() {
        return Ok(false);
    }
    let Some(company) = tx.link(LINE, id, "company_id")? else {
        return Ok(false);
    };
    let blocks = field("company_id")
        .eq(company)
        .and(field(settings::MISSING).eq(settings::BLOCK));
    if tx.count(SETTINGS, blocks)? == 0 {
        return Ok(false);
    }
    let Some(entry) = tx.link(LINE, id, "move_id")? else {
        return Ok(false);
    };
    // The stock notes its entry only after it was posted, so the entry itself has to say that nobody wrote it.
    if tx.flag(entry::MODEL, entry, "is_automatic")?
        || tx.flag(entry::MODEL, entry, "is_exchange")?
        || tx.link(entry::MODEL, entry, "payment_id")?.is_some()
    {
        return Ok(false);
    }
    Ok(find::of_line(tx, id)? == Found::Free(None))
}
