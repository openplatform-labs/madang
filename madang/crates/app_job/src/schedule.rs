//! When the work is done. An element starts when those before it are finished, unless somebody has chosen its day, and
//! that day never moves. The dates are worked out each time, for they depend on what is finished and on today: what is
//! late now moves what comes after it, without anybody writing a date.

mod dates;

pub use dates::{Span, spans};

use crate::{MANAGER, OWNER, USER, element, job, must, refuse};
use mbase::{Date, Error, Res};
use mkernel::*;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

/// That one element comes before another.
pub const MODEL: &str = "job.link";
/// The day that somebody has chosen for the start.
pub const FIXED: &str = "start_set";
const MOST_DAYS: i64 = 3_650;
const MOST_LAG: i64 = 365;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    links(b)?;
    b.extend(element::MODEL)
        .field(
            "days",
            integer("기간(일)")
                .tracked()
                .help("시작하는 날부터 끝나는 날까지 며칠인지입니다. 쉬는 날도 셉니다. 비워 두면 일정에 나오지 않습니다."),
        )
        .field(
            FIXED,
            date("시작일 고정")
                .tracked()
                .help("적으면 앞의 작업이 늦어도 이 날은 움직이지 않습니다. 비워 두면 앞의 작업이 끝난 다음 날이고, 앞의 작업이 없으면 프로젝트의 시작일입니다."),
        )
        .field("before_ids", one2many("먼저 끝나야 하는 작업", MODEL, "after_id"))
        .field("after_ids", one2many("뒤에 오는 작업", MODEL, "before_id"))
        .field("starts", date("시작"))
        .field("ends", date("끝"))
        .field(
            "is_late",
            boolean("늦음").help("끝날 날이 지났는데 진척이 100%가 아닙니다."),
        )
        .field(
            "is_clash",
            boolean("앞의 작업과 겹침")
                .help("고정한 시작일이 앞의 작업이 끝나는 날보다 빠릅니다."),
        )
        .compute(
            &["starts", "ends", "is_late", "is_clash"],
            fill,
            &[
                "job_id.date",
                "job_id.element_ids.parent_id",
                "job_id.element_ids.days",
                "job_id.element_ids.start_set",
                "job_id.element_ids.begun_on",
                "job_id.element_ids.finished_on",
                "job_id.element_ids.before_ids.before_id",
                "job_id.element_ids.before_ids.lag",
            ],
        )
        .constraint(&["days", FIXED], check)
        .done()?;
    b.extend(job::MODEL)
        .field(
            "ends",
            date("끝날 것으로 보는 날").help("작업의 일정에서 가장 늦게 끝나는 날입니다."),
        )
        .field("is_late", boolean("납기를 넘김"))
        .compute(&["ends", "is_late"], whole, &["due", "element_ids.ends"])
        .action(
            Action::new("schedule", "일정", open_action)
                .read_only()
                .visible_when(field("element_ids").is_set())
                .groups(&[USER]),
        )
        .done()
}

fn links(b: &mut Builder) -> Res<()> {
    let end = |label: &str| {
        many2one(label, element::MODEL)
            .required()
            .on_delete_cascade()
            .limit_to(field("is_leaf").eq(true))
    };
    b.model(MODEL, "작업의 앞뒤")
        .field("after_id", end("작업"))
        .field("before_id", end("먼저 끝나야 하는 작업"))
        .field(
            "lag",
            integer("여유(일)")
                .default(0)
                .help("앞의 작업이 끝나고 며칠을 비우는지입니다. 앞의 작업이 끝나기 전에 시작해도 되면 앞에 -를 붙입니다."),
        )
        .field(
            "company_id",
            related("회사", "after_id.company_id").stored(),
        )
        .order("after_id, id")
        .private_names()
        .unique(
            &["after_id", "before_id"],
            "같은 작업을 앞에 두 번 두었습니다.",
        )
        .constraint(&["after_id", "before_id", "lag"], check_link)
        .permit(USER, "r", field("after_id").allows(Access::Read))
        .permit(OWNER, "crud", job::led_by_me("after_id.job_id.user_id"))
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies())
        .done()
}

/// Whether anything says when it comes.
pub(crate) fn names(tx: &mut Tx, element: i64) -> Res<bool> {
    let own = field("after_id")
        .eq(element)
        .or(field("before_id").eq(element));
    Ok(tx.count(MODEL, own)? > 0)
}

fn check(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let days = tx.int(element::MODEL, *id, "days")?;
        if !(0..=MOST_DAYS).contains(&days) {
            return Err(Error::Invalid(format!(
                "'기간(일)'은 1부터 {MOST_DAYS}까지입니다."
            )));
        }
    }
    Ok(())
}

fn check_link(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let after = must(tx.link(MODEL, *id, "after_id")?, "작업")?;
        let before = must(tx.link(MODEL, *id, "before_id")?, "먼저 끝나야 하는 작업")?;
        let own = tx.link(element::MODEL, after, "job_id")?;
        let is_fit = tx.link(element::MODEL, before, "job_id")? == own
            && tx.flag(element::MODEL, after, "is_leaf")?
            && tx.flag(element::MODEL, before, "is_leaf")?;
        if !is_fit {
            return Err(refuse(
                "앞뒤는 같은 프로젝트의 맨 아래 작업끼리만 잇습니다.",
            ));
        }
        let lag = tx.int(MODEL, *id, "lag")?;
        if !(-MOST_LAG..=MOST_LAG).contains(&lag) {
            return Err(Error::Invalid(format!(
                "'여유(일)'는 -{MOST_LAG}부터 {MOST_LAG}까지입니다."
            )));
        }
        if leads_to(tx, after, before)? {
            let name = tx.text(element::MODEL, before, "name")?;
            return Err(Error::Invalid(format!(
                "'{name}'은(는) 이 작업이 끝나야 시작합니다. 서로를 기다리게 할 수 없습니다."
            )));
        }
    }
    Ok(())
}

/// Whether the second element waits for the first, or is it.
fn leads_to(tx: &mut Tx, first: i64, second: i64) -> Res<bool> {
    let (mut open, mut seen) = (vec![first], BTreeSet::new());
    while let Some(id) = open.pop() {
        if id == second {
            return Ok(true);
        }
        if seen.insert(id) {
            for link in tx.links(element::MODEL, id, "after_ids")? {
                open.extend(tx.link(MODEL, link, "after_id")?);
            }
        }
    }
    Ok(false)
}

fn fill(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let mut known: BTreeMap<i64, BTreeMap<i64, Span>> = BTreeMap::new();
    for id in ids {
        let mut own = Span::default();
        if let Some(job) = tx.link(element::MODEL, *id, "job_id")? {
            let spans = match known.entry(job) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(place) => {
                    let today = tx.today();
                    place.insert(spans(tx, job, today)?)
                }
            };
            own = spans.get(id).copied().unwrap_or_default();
        }
        tx.assign(
            element::MODEL,
            *id,
            "starts",
            own.dates.map(|(first, _)| first),
        )?;
        tx.assign(element::MODEL, *id, "ends", own.dates.map(|(_, last)| last))?;
        tx.assign(element::MODEL, *id, "is_late", own.is_late)?;
        tx.assign(element::MODEL, *id, "is_clash", own.is_clash)?;
    }
    Ok(())
}

fn whole(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut last: Option<Date> = None;
        for own in tx.links(job::MODEL, *id, "element_ids")? {
            last = last.max(tx.date(element::MODEL, own, "ends")?);
        }
        let due = tx.date(job::MODEL, *id, "due")?;
        let is_late = last.zip(due).is_some_and(|(last, due)| last > due);
        tx.assign(job::MODEL, *id, "ends", last)?;
        tx.assign(job::MODEL, *id, "is_late", is_late)?;
    }
    Ok(())
}

fn open_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let [job] = ids else {
        return Err(refuse("프로젝트 하나를 고르십시오."));
    };
    let title = tx.text(job::MODEL, *job, "label")?;
    Ok(Outcome::OpenList {
        model: element::MODEL.to_string(),
        domain: field("job_id").eq(*job),
        title,
    })
}
