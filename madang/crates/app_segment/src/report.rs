//! The income statement with a column for each segment. The rows and the sums are those of `app_account`, which only gets
//! told how to cut the columns, so the last one can't be another than that of the income statement itself.

use crate::axis::OF;
use crate::owner::{OWNER, OWNERS};
use crate::{missing, refuse, segment, settings};
use app_account::entry::LINE;
use app_account::report::income::{self, Part, Split};
use app_account::report::{since_param, spans, until_param};
use app_account::settings::MODEL as SETTINGS;
use app_account::{READER, REPORTS};
use mbase::{Date, Dec, Res};
use mkernel::*;
use mui::*;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const KEY: &str = "segment.income";
/// The way to cut the columns that isn't one of periods.
const BY_SEGMENT: &str = "segments";
/// More don't fit beside each other.
const MOST: usize = 12;
const NOBODY: &str = "지정 안 됨";
/// The sum for whoever is in charge of several, and doesn't see that of the company.
const MINE: &str = "맡은 부문";

pub(crate) fn screens(s: &mut Screens) {
    let mut ways = vec![(BY_SEGMENT, "부문마다")];
    ways.extend(income::WAYS);
    s.report(
        ReportView::new(KEY, "부문별 손익계산서", run)
            .stage(REPORTS)
            .groups(&[READER, OWNER])
            .param(since_param())
            .param(until_param())
            .param(Param::record("segment", "부문", segment::MODEL))
            .param(
                Param::choice("compare", "나누기", &ways)
                    .required()
                    .default(BY_SEGMENT),
            )
            .shortcuts(spans),
    );
}

struct Segment {
    name: String,
    full_name: String,
    parent: Option<i64>,
}

/// All of the company as they stand today, also those that aren't used any more.
struct Tree(BTreeMap<i64, Segment>);

impl Tree {
    fn of(tx: &mut Tx, company: i64) -> Res<Tree> {
        let mut found = BTreeMap::new();
        let own = Query::new(field("company_id").eq(company)).archived();
        for id in tx.page(segment::MODEL, &own)? {
            let segment = Segment {
                name: tx.text(segment::MODEL, id, "name")?,
                full_name: tx.text(segment::MODEL, id, "full_name")?,
                parent: tx.link(segment::MODEL, id, "parent_id")?,
            };
            found.insert(id, segment);
        }
        Ok(Tree(found))
    }

    /// What the user is in charge of, as if there were no others. What stands below one of theirs is theirs too.
    fn mine(mut self, tx: &mut Tx) -> Res<Tree> {
        let own = Query::new(field(OWNERS).eq(me())).archived();
        let mine: BTreeSet<i64> = tx.page(segment::MODEL, &own)?.into_iter().collect();
        self.0.retain(|id, _| mine.contains(id));
        for own in self.0.values_mut() {
            own.parent = own.parent.filter(|id| mine.contains(id));
        }
        Ok(self)
    }

    /// The only one that has none above it.
    fn top(&self) -> Option<i64> {
        let mut tops = self.0.iter().filter(|(_, own)| own.parent.is_none());
        let first = tops.next().map(|(id, _)| *id);
        first.filter(|_| tops.next().is_none())
    }

    fn all(&self) -> Domain {
        let ids: Vec<i64> = self.0.keys().copied().collect();
        field(OF).is_in(ids)
    }

    fn has_below(&self, id: i64) -> bool {
        self.0.values().any(|own| own.parent == Some(id))
    }

    /// Itself, or the one above it that stands right below `top`. `None` if it isn't below it.
    fn step(&self, id: i64, top: Option<i64>) -> Option<i64> {
        let mut at = id;
        // No way up is longer than there are segments.
        for _ in 0..self.0.len() {
            let parent = self.0.get(&at)?.parent;
            if parent == top {
                return Some(at);
            }
            at = parent?;
        }
        None
    }

    /// With itself.
    fn below(&self, id: i64) -> Vec<i64> {
        let is_below = |own: &i64| *own == id || self.step(*own, Some(id)).is_some();
        self.0.keys().copied().filter(is_below).collect()
    }
}

struct Column {
    part: Part,
    /// The segment that a press goes into, if it has others below that aren't shown.
    into: Option<i64>,
    size: Dec,
}

fn run(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let company = tx
        .company()
        .ok_or_else(|| refuse("회사를 골라 주십시오."))?;
    let tree = Tree::of(tx, company)?;
    if tree.0.is_empty() {
        return Err(refuse(
            "부문이 없습니다. 회계 관리 권한이 있는 사람이 기준 정보의 '부문'에서 만들 수 있습니다.",
        ));
    }
    let mut chosen = params.link("segment").ok();
    if chosen.is_some_and(|id| !tree.0.contains_key(&id)) {
        return Err(refuse("다른 회사의 부문입니다."));
    }
    let sees_all = tx.is_program() || tx.has_group(READER)?;
    let tree = if sees_all { tree } else { tree.mine(tx)? };
    if tree.0.is_empty() {
        return Err(refuse(
            "책임자인 부문이 없습니다. 회계 관리 권한이 있는 사람이 기준 정보의 '부문'에서 정할 수 있습니다.",
        ));
    }
    if chosen.is_some_and(|id| !tree.0.contains_key(&id)) {
        return Err(refuse("책임자인 부문과 그 아래 부문만 볼 수 있습니다."));
    }
    if !sees_all {
        chosen = chosen.or(tree.top());
    }
    // Who is in charge of a segment reads no settings, but these two say what the columns are.
    let begun = tx.sudo(|tx| {
        Ok(match tx.find(SETTINGS, field("company_id").eq(company))? {
            Some(own) => {
                let since = tx.date(SETTINGS, own, settings::SINCE)?;
                (since, tx.link(SETTINGS, own, settings::COMMON)?)
            }
            None => (None, None),
        })
    })?;
    let way = params.text("compare");
    let is_cut = way == BY_SEGMENT && chosen.is_none_or(|id| tree.has_below(id));
    if is_cut {
        return by_segments(tx, params, &tree, chosen, begun, sees_all);
    }
    let own = match chosen {
        Some(id) => field(OF).is_in(tree.below(id)),
        None if sees_all => Domain::All,
        None => tree.all(),
    };
    let params = if way == BY_SEGMENT {
        params.clone().set("compare", "months")
    } else {
        params.clone()
    };
    let mut report = income::by_periods(tx, &params, own)?;
    if let Some(id) = chosen {
        if let Some(own) = tree.0.get(&id) {
            report.note = format!("{}, {}", own.full_name, report.note);
        }
        if let Some(words) = before(&params, begun.0) {
            add_note(&mut report, &format!("{words} 여기에 없습니다."));
        }
    } else if !sees_all {
        report.note = format!("{MINE}, {}", report.note);
    }
    Ok(report)
}

fn add_note(report: &mut Report, words: &str) {
    report.note = format!("{} · {words}", report.note);
}

/// The days before the company began with segments, if the report is about some of them.
fn before(params: &Vals, begun: Option<Date>) -> Option<String> {
    let Some(begun) = begun else {
        return Some("'부문 시작일'을 정하지 않아 부문을 적지 않은 줄은".to_string());
    };
    let since = params.date("since").ok()?;
    let day = begun.korean();
    (since < begun).then(|| format!("{day} 앞의 줄은 부문을 적기 전이라"))
}

fn by_segments(
    tx: &mut Tx,
    params: &Vals,
    tree: &Tree,
    chosen: Option<i64>,
    (begun, common): (Option<Date>, Option<i64>),
    sees_all: bool,
) -> Res<Report> {
    let split = Split::of(tx, params, OF)?;
    let (since, until) = split.days();
    let sizes = split.sizes()?;
    let mut columns = columns(tree, chosen, &sizes, false)?;
    let is_short = columns.len() > MOST;
    if is_short {
        columns = self::columns(tree, chosen, &sizes, true)?;
    }
    gather(&mut columns)?;
    // What is of all of them stands after what is of one.
    let is_common = |own: &Column| common.is_some() && own.part.keys == [common];
    columns.sort_by_key(is_common);
    let is_company = chosen.is_none() && sees_all;
    let has_nobody = is_company && sizes.iter().any(|(key, _)| key.is_none());
    if has_nobody {
        columns.push(Column {
            part: Part {
                label: NOBODY.to_string(),
                keys: vec![None],
            },
            into: None,
            size: Dec::ZERO,
        });
    }
    let parts: Vec<Part> = columns.iter().map(|own| own.part.clone()).collect();
    let (all, sum) = match chosen.and_then(|id| tree.0.get(&id).map(|own| (id, own))) {
        Some((id, own)) => (field(OF).is_in(tree.below(id)), own.name.as_str()),
        None if sees_all => (Domain::All, "회사"),
        None => (tree.all(), MINE),
    };
    let mut report = split.report(&parts, all, sum)?;
    for (place, column) in columns.iter().enumerate() {
        let Some(into) = column.into else {
            continue;
        };
        let address = format!("report/{KEY}?segment={into}&since={since}&until={until}");
        for row in report.rows.iter_mut().filter(|row| row.opens.is_some()) {
            let place = place.saturating_add(1);
            row.cells_lead.push((place, address.clone()));
        }
    }
    if has_nobody && let Some(words) = before(params, begun) {
        add_note(&mut report, &format!("{words} '{NOBODY}'에 있습니다."));
    }
    if is_company {
        show_missing(tx, &mut report, (since, until))?;
    }
    if is_short {
        add_note(
            &mut report,
            "지금의 부문 구조로 더했습니다. 아래 부문이 있는 열을 누르면 그 안을 봅니다.",
        );
    }
    Ok(report)
}

/// The segments that have lines, or the ones right below the chosen one with all that is in them.
fn columns(
    tree: &Tree,
    chosen: Option<i64>,
    sizes: &[(Option<i64>, Dec)],
    is_short: bool,
) -> Res<Vec<Column>> {
    let mut found: BTreeMap<i64, Column> = BTreeMap::new();
    for (key, size) in sizes {
        let Some((id, step)) = key.and_then(|id| Some((id, tree.step(id, chosen)?))) else {
            continue;
        };
        let at = if is_short { step } else { id };
        let Some(own) = tree.0.get(&at) else {
            continue;
        };
        let column = found.entry(at).or_insert_with(|| Column {
            part: Part {
                label: own.name.clone(),
                keys: Vec::new(),
            },
            into: (is_short && tree.has_below(at)).then_some(at),
            size: Dec::ZERO,
        });
        column.part.keys.push(Some(id));
        column.size = column.size.add(*size)?;
    }
    let mut found: Vec<(&str, Column)> = found
        .into_iter()
        .filter_map(|(id, column)| Some((tree.0.get(&id)?.full_name.as_str(), column)))
        .collect();
    found.sort_by_key(|(name, _)| *name);
    Ok(found.into_iter().map(|(_, column)| column).collect())
}

/// If there are still too many, the smallest stand in one column, so that they add up.
fn gather(columns: &mut Vec<Column>) -> Res<()> {
    if columns.len() <= MOST {
        return Ok(());
    }
    let mut places: Vec<(Dec, usize)> = columns
        .iter()
        .enumerate()
        .map(|(place, own)| (own.size, place))
        .collect();
    places.sort();
    places.truncate(columns.len().saturating_sub(MOST.saturating_sub(1)));
    let small: BTreeSet<usize> = places.into_iter().map(|(_, place)| place).collect();
    let (mut rest, mut kept) = (Vec::new(), Vec::new());
    for (place, own) in columns.drain(..).enumerate() {
        if small.contains(&place) {
            rest.push(own);
        } else {
            kept.push(own);
        }
    }
    *columns = kept;
    columns.push(Column {
        part: Part {
            label: format!("그 밖의 부문 {}곳", rest.len()),
            keys: rest.into_iter().flat_map(|own| own.part.keys).collect(),
        },
        into: None,
        size: Dec::ZERO,
    });
    Ok(())
}

/// Below the result stands how many lines still want a segment. It opens them in one list.
fn show_missing(tx: &mut Tx, report: &mut Report, days: (Date, Date)) -> Res<()> {
    let company = field("company_id").eq(tx.company());
    let within = field("date").ge(days.0).and(field("date").le(days.1));
    let domain = missing::all(tx)?.and(company).and(within);
    let count = tx.count(LINE, domain.clone())?;
    if count > 0 {
        let words = format!("{} {count}개", missing::TITLE);
        let opens = Outcome::OpenList {
            model: LINE.to_string(),
            domain,
            title: missing::TITLE.to_string(),
        };
        let row = ReportRow::new(vec![ReportCell::Text(words)]);
        report.row(row.tone(Tone::Warn).opens(opens));
    }
    Ok(())
}
