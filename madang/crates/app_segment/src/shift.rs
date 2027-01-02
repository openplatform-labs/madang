//! Posted lines that are of the wrong segment. They stay as they are, and a general entry takes their amounts out of the
//! one segment and puts them into the other, on the same account. The result of the company is the same before and after.

use crate::axis::OF;
use crate::{find, refuse, segment};
use app_account::entry::{self, LINE};
use app_account::{USER, settings};
use mbase::{Date, Dec, Error, Res};
use mkernel::*;
use std::collections::{BTreeMap, BTreeSet};

/// The line whose amount a line of such an entry takes out or puts in.
pub const MOVED: &str = "segment_moved_id";
pub(crate) const ACTION: &str = "move_segment";
pub(crate) const DIALOG: &str = "segment.move";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(LINE)
        .field(
            MOVED,
            many2one("부문을 옮긴 줄", LINE)
                .on_delete_restrict()
                .readonly()
                .no_copy()
                .indexed(),
        )
        .action(
            Action::new(ACTION, "부문 옮기기", run)
                .visible_when(
                    field("state")
                        .eq("posted")
                        .and(field("account_type").is_in(find::RESULT))
                        .and(field("company_id.has_segments").eq(true)),
                )
                .groups(&[USER])
                .read_only()
                .sudo(),
        )
        .done()
}

/// The line that has put the amount of this one into another segment, unless it was taken back.
pub(crate) fn put(tx: &mut Tx, id: i64) -> Res<Option<i64>> {
    let amount = tx.dec(LINE, id, "balance")?;
    let moved = field(MOVED).eq(id).and(field("state").eq("posted"));
    for line in tx.search(LINE, moved)? {
        if tx.dec(LINE, line, "balance")? != amount {
            continue;
        }
        let back = field("mirror_of_id")
            .eq(line)
            .and(field("state").ne("cancelled"));
        if tx.count(LINE, back)? == 0 {
            return Ok(Some(line));
        }
    }
    Ok(None)
}

/// The segment that has the amount of the line by now.
pub(crate) fn stands(tx: &mut Tx, id: i64) -> Res<Option<i64>> {
    let mut last = id;
    while let Some(next) = put(tx, last)? {
        last = next;
    }
    tx.link(LINE, last, OF)
}

/// An entry that isn't posted any more must not leave a move of its amount behind, nor be one.
pub(crate) fn check_opened(tx: &mut Tx, id: i64) -> Res<()> {
    if tx.link(LINE, id, MOVED)?.is_some() {
        return Err(refuse(
            "부문을 옮긴 전표는 초안으로 되돌릴 수 없습니다. 역분개하십시오.",
        ));
    }
    if put(tx, id)?.is_some() {
        return Err(refuse(
            "이 전표에는 부문을 옮긴 줄이 있습니다. 먼저 옮긴 전표를 역분개하십시오.",
        ));
    }
    Ok(())
}

fn run(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    if !args.has("segment") {
        return Ok(Outcome::Dialog {
            name: DIALOG.to_string(),
            args: Vals::new(),
        });
    }
    let made = shift(
        tx,
        ids,
        args.link("segment")?,
        args.date("date")?,
        &args.text("reason"),
    )?;
    Ok(match made.as_slice() {
        [entry] => Outcome::open(entry::MODEL, *entry),
        _ => Outcome::Notice(format!(
            "부문을 옮기는 전표 {}건을 만들었습니다.",
            made.len()
        )),
    })
}

/// The dialog begins with today, or the first day after what is closed.
pub(crate) fn start(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    tx.sudo(|tx| {
        let mut date = tx.today();
        for id in ids {
            if let Some(company) = tx.link(LINE, *id, "company_id")? {
                date = settings::open_day(tx, company, date)?;
            }
            date = date.max(tx.date(LINE, *id, "date")?.unwrap_or(date));
        }
        Ok(vals! { "date" => date })
    })
}

/// Posts an entry for each company that the lines are of. Refunds and reversals of these lines go along, or the old
/// segment would be left with them alone.
pub fn shift(tx: &mut Tx, ids: &[i64], to: i64, date: Date, reason: &str) -> Res<Vec<i64>> {
    if reason.trim().is_empty() {
        return Err(refuse("'사유'를 적으십시오."));
    }
    if !tx.flag(segment::MODEL, to, "active")? || !tx.flag(segment::MODEL, to, "is_leaf")? {
        return Err(refuse("사용 중인 맨 아래 부문으로만 옮길 수 있습니다."));
    }
    let mut lines: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    let mut all: BTreeSet<i64> = BTreeSet::new();
    for id in ids {
        check(tx, *id, to, date)?;
        all.insert(*id);
    }
    for id in ids {
        let from = tx.link(LINE, *id, OF)?;
        let back = field("refund_of").eq(*id).or(field("mirror_of_id").eq(*id));
        for line in tx.search(LINE, back.and(field("state").eq("posted")))? {
            if put(tx, line)?.is_none() && tx.link(LINE, line, OF)? == from && all.insert(line) {
                check(tx, line, to, date)?;
            }
        }
    }
    for id in all {
        if let Some(company) = tx.link(LINE, id, "company_id")? {
            lines.entry(company).or_default().push(id);
        }
    }
    let mut made = Vec::new();
    for (company, ids) in lines {
        if tx.link(segment::MODEL, to, "company_id")? != Some(company) {
            return Err(refuse("줄과 부문의 회사가 다릅니다."));
        }
        settings::check_open(tx, company, date)?;
        made.push(post(tx, company, &ids, to, date, reason)?);
    }
    Ok(made)
}

fn check(tx: &mut Tx, id: i64, to: i64, date: Date) -> Res<()> {
    let label = tx.text(LINE, id, "number")?;
    let is_result = find::RESULT.contains(&tx.text(LINE, id, "account_type")?.as_str());
    let amount = tx.dec(LINE, id, "balance")?;
    let wrong = if tx.text(LINE, id, "state")? != "posted" || !is_result {
        "에서 고른 줄은 전기한 손익의 줄이 아닙니다."
    } else if amount.is_zero() {
        "에서 고른 줄에는 금액이 없습니다."
    } else if is_taken_out(tx, id, amount)? {
        "의 줄은 부문에서 뺀 금액입니다. 넣은 쪽의 줄을 고르십시오."
    } else if tx
        .link(LINE, id, &format!("mirror_of_id.{MOVED}"))?
        .is_some()
    {
        // The line that was moved first has its amount again, and would be told to have it twice.
        "의 줄은 부문을 옮긴 것을 되돌린 금액입니다. 처음에 옮겼던 줄을 고르십시오."
    } else if put(tx, id)?.is_some() {
        "의 줄은 이미 다른 부문으로 옮겼습니다. 옮긴 전표의 줄을 고르십시오."
    } else if tx.link(LINE, id, OF)? == Some(to) {
        "의 줄은 이미 그 부문의 것입니다."
    } else if tx.date(LINE, id, "date")?.is_some_and(|own| date < own) {
        "의 줄을 전표일보다 먼저 옮길 수 없습니다."
    } else {
        return Ok(());
    };
    Err(Error::Invalid(format!("{label}{wrong}")))
}

/// Whether the line is the side of a move that leaves the old segment.
fn is_taken_out(tx: &mut Tx, id: i64, amount: Dec) -> Res<bool> {
    match tx.link(LINE, id, MOVED)? {
        Some(first) => Ok(tx.dec(LINE, first, "balance")? != amount),
        None => Ok(false),
    }
}

fn post(tx: &mut Tx, company: i64, ids: &[i64], to: i64, date: Date, reason: &str) -> Res<i64> {
    let mut lines = Vec::new();
    let mut names = BTreeSet::new();
    for id in ids {
        names.insert(tx.text(LINE, *id, "number")?);
        let (debit, credit) = (tx.dec(LINE, *id, "debit")?, tx.dec(LINE, *id, "credit")?);
        let from = tx.link(LINE, *id, OF)?;
        for (segment, debit, credit) in [(from, credit, debit), (Some(to), debit, credit)] {
            lines.push(vals! {
                "account_id" => tx.link(LINE, *id, "account_id")?,
                "name" => tx.text(LINE, *id, "what")?,
                "debit" => debit,
                "credit" => credit,
                OF => segment,
                MOVED => *id,
            });
        }
    }
    let origin = match names.pop_first() {
        Some(first) if names.is_empty() => first,
        Some(first) => format!("{first} 외 {}건", names.len()),
        None => String::new(),
    };
    let vals = vals! {
        "company_id" => company,
        "date" => date,
        "origin" => origin,
        "note" => format!("부문 옮기기: {reason}"),
    };
    entry::create_posted(tx, vals, lines)
}
