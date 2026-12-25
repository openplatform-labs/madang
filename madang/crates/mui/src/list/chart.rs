//! A list as a chart.

use crate::a2ui::{ChartCategory, ChartData, ChartKind, ChartSeries};
use crate::format::{self, Sum};
use crate::list::key::{key_of, label_or_empty};
use crate::list::period;
use crate::list::sums::TOO_LARGE;
use crate::spot::{options, split_period, spot};
use crate::views::{ChartView, ListView};
use mbase::{Dec, Error, Res};
use mkernel::{Domain, Tx, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The browser has colors for five.
const MAX_SERIES: usize = 5;
const MAX_PERIODS: usize = 60;
const MAX_CATEGORIES: usize = 20;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shown {
    pub data: ChartData,
    /// What the user has to know about it.
    pub note: Option<String>,
}

/// The records behind a part of a chart.
#[derive(Debug, Clone, PartialEq)]
pub struct Picked {
    pub domain: Domain,
    pub title: String,
}

/// One number of a chart.
struct Part {
    category: Value,
    category_label: String,
    /// The value of `ChartView::series` and the currency.
    series: (Value, Option<i64>),
    series_label: String,
    count: usize,
    value: Dec,
    domain: Domain,
}

struct Series {
    key: (Value, Option<i64>),
    label: String,
    count: usize,
}

/// What is added up, and by what: `합계 · 날짜(월)`.
pub fn title(tx: &Tx, view: &ListView, chart: &ChartView) -> Res<String> {
    let measure = measure(tx, view, chart)?;
    let by = period::way_label(tx.registry(), &view.model, &chart.by)?;
    Ok(format!("{measure} · {by}"))
}

fn measure(tx: &Tx, view: &ListView, chart: &ChartView) -> Res<String> {
    match &chart.sum {
        Some(path) => Ok(spot(tx.registry(), &view.model, path)?.field.label.clone()),
        None => Ok("건수".to_string()),
    }
}

/// Counts or sums by category. Each currency is a series of its own, and there are at most five series.
pub fn shown(tx: &mut Tx, view: &ListView, chart: &ChartView, matches: &Domain) -> Res<Shown> {
    let parts = match parts(tx, view, chart, matches) {
        Err(Error::Overflow) => {
            return Ok(Shown {
                data: ChartData::default(),
                note: Some(TOO_LARGE.to_string()),
            });
        }
        parts => parts?,
    };
    let mut notes: Vec<String> = Vec::new();
    let most = match chart.kind {
        ChartKind::Donut => 1,
        ChartKind::Bar | ChartKind::Line => MAX_SERIES,
    };
    let (series, is_cut) = series(tx, view, chart, &parts, most)?;
    if is_cut {
        let names: Vec<&str> = series.iter().map(|one| one.label.as_str()).collect();
        notes.push(format!("많은 것만 보입니다: {}", names.join(", ")));
    }
    let main = series.first().map(|series| &series.key);
    let categories = categories(tx, chart, &parts, main, &mut notes)?;
    let mut values: BTreeMap<(&Value, &(Value, Option<i64>)), Dec> = BTreeMap::new();
    for part in &parts {
        values.insert((&part.category, &part.series), part.value);
    }
    let mut data = ChartData::default();
    for one in &series {
        let mut drawn = ChartSeries {
            id: series_id(&one.key),
            label: one.label.clone(),
            ..ChartSeries::default()
        };
        for (category, _) in &categories {
            let value = values.get(&(category, &one.key)).copied();
            let value = value.unwrap_or(Dec::ZERO);
            drawn.texts.push(text(tx, view, chart, value, one.key.1)?);
            drawn.points.push(value);
        }
        data.series.push(drawn);
    }
    for (value, label) in categories {
        data.categories.push(ChartCategory {
            id: key_of(&value),
            label,
        });
    }
    Ok(Shown {
        data,
        note: (!notes.is_empty()).then(|| notes.join(" · ")),
    })
}

/// The records behind a category and a series, whose ids came from `shown`. No series means all of them.
pub fn part(
    tx: &mut Tx,
    view: &ListView,
    chart: &ChartView,
    within: &Domain,
    category: &str,
    series: &str,
) -> Res<Picked> {
    let mut found = parts(tx, view, chart, within)?;
    let has_currencies = has_currencies(found.iter().map(|part| part.series.1));
    found.retain(|part| {
        key_of(&part.category) == category
            && (series.is_empty() || series_id(&part.series) == series)
    });
    let Some(first) = found.first() else {
        return Err(Error::Invalid("이 부분에는 문서가 없습니다.".to_string()));
    };
    let (by, _) = split_period(&chart.by);
    let by = &spot(tx.registry(), &view.model, by)?.field.label;
    let mut names = vec![format!("{by}: {}", first.category_label)];
    if !series.is_empty() {
        names.push(first.series_label.clone());
        if has_currencies {
            names.push(currency_name(tx, view, chart, first.series.1)?);
        }
        names.retain(|name| !name.is_empty());
    }
    Ok(Picked {
        title: names.join(" · "),
        domain: found
            .into_iter()
            .fold(Domain::Nothing, |all, part| all.or(part.domain)),
    })
}

fn parts(tx: &mut Tx, view: &ListView, chart: &ChartView, matches: &Domain) -> Res<Vec<Part>> {
    let currency = match &chart.sum {
        Some(path) => tx.registry().currency_path(&view.model, path)?,
        None => None,
    };
    let mut ways = vec![chart.by.as_str()];
    ways.extend(chart.series.as_deref());
    ways.extend(currency.as_deref());
    let sums: Vec<&str> = chart.sum.as_deref().into_iter().collect();
    let mut parts = Vec::new();
    for group in tx.group(&view.model, matches.clone(), &ways, &sums)? {
        let mut keys = group.keys.into_iter();
        let mut labels = group.labels.iter().map(|label| label_or_empty(label));
        let category = keys.next().unwrap_or_default();
        let category_label = labels.next().unwrap_or_default();
        let (mut series, mut series_label) = (Value::Null, String::new());
        if chart.series.is_some() {
            series = keys.next().unwrap_or_default();
            series_label = labels.next().unwrap_or_default();
        }
        let value = match group.sums.first() {
            Some(sum) => *sum,
            None => Dec::from_int(i64::try_from(group.count).map_err(|_| Error::Overflow)?)?,
        };
        let one = keys.next().and_then(|key| key.as_ref_id());
        if currency.is_some() && one.is_none() && value.is_zero() {
            // There is no amount, or it is behind a record that the user may not read.
            continue;
        }
        parts.push(Part {
            category,
            category_label,
            series: (series, one),
            series_label,
            count: group.count,
            value,
            domain: group.domain,
        });
    }
    Ok(parts)
}

/// Those with the most records, `most` of them, and whether there are others. The options of a choice field stand in
/// their own order.
fn series(
    tx: &mut Tx,
    view: &ListView,
    chart: &ChartView,
    parts: &[Part],
    most: usize,
) -> Res<(Vec<Series>, bool)> {
    let mut found: Vec<Series> = Vec::new();
    for part in parts {
        match found.iter_mut().find(|one| one.key == part.series) {
            Some(one) => one.count = one.count.saturating_add(part.count),
            None => found.push(Series {
                key: part.series.clone(),
                label: part.series_label.clone(),
                count: part.count,
            }),
        }
    }
    found.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.key.cmp(&b.key)));
    let is_cut = found.len() > most;
    if has_currencies(found.iter().map(|one| one.key.1)) {
        for one in &mut found {
            let currency = currency_name(tx, view, chart, one.key.1)?;
            one.label = match one.label.as_str() {
                "" => currency,
                label => format!("{label} · {currency}"),
            };
        }
    }
    found.truncate(most);
    if chart.series.is_none() {
        let measure = measure(tx, view, chart)?;
        for one in found.iter_mut().filter(|one| one.label.is_empty()) {
            one.label = measure.clone();
        }
    }
    if let Some(path) = &chart.series {
        let field = spot(tx.registry(), &view.model, split_period(path).0)?.field;
        let place = |one: &Series| {
            let mut options = options(field).iter();
            options.position(|(option, _)| Value::Text(option.clone()) == one.key.0)
        };
        // The sort keeps the order of what has the same place.
        found.sort_by_key(place);
    }
    Ok((found, is_cut))
}

/// Whether there is more than one, so that each has to be named.
fn has_currencies<I: Iterator<Item = Option<i64>>>(mut currencies: I) -> bool {
    let first = currencies.next();
    currencies.any(|one| Some(one) != first)
}

fn currency_name(
    tx: &mut Tx,
    view: &ListView,
    chart: &ChartView,
    currency: Option<i64>,
) -> Res<String> {
    let (Some(currency), Some(path)) = (currency, &chart.sum) else {
        return Ok("통화 없음".to_string());
    };
    let at = spot(tx.registry(), &view.model, path)?;
    let model = tx.registry().currency_model(at.model, &at.field.name)?;
    tx.sudo(|tx| tx.label(model, currency))
}

/// The categories with their labels. Periods have no gaps. Of other values, those with the largest numbers are shown.
fn categories(
    tx: &Tx,
    chart: &ChartView,
    parts: &[Part],
    main: Option<&(Value, Option<i64>)>,
    notes: &mut Vec<String>,
) -> Res<Vec<(Value, String)>> {
    let mut found: Vec<(Value, String)> = Vec::new();
    let mut seen: BTreeSet<&Value> = BTreeSet::new();
    let mut sizes: BTreeMap<&Value, Dec> = BTreeMap::new();
    for part in parts {
        if seen.insert(&part.category) {
            found.push((part.category.clone(), part.category_label.clone()));
        }
        if Some(&part.series) == main {
            sizes.insert(&part.category, part.value.abs()?);
        }
    }
    if let (_, Some(period)) = split_period(&chart.by) {
        let mut starts: Vec<Value> = found.iter().map(|(key, _)| key.clone()).collect();
        starts.retain(|key| !key.is_empty());
        let first = starts.first().cloned();
        let starts = period::without_gaps(tx, &starts, period, MAX_PERIODS)?;
        if starts.first() != first.as_ref() {
            notes.push(format!("최근 {MAX_PERIODS}개 기간만 보입니다."));
        }
        let mut periods = Vec::new();
        for start in starts {
            let day = period::day_of(&start, tx.zone());
            let label = day.map(|day| period::short_label(day, period));
            periods.push((start, label.unwrap_or_default()));
        }
        // What has no date stands at the end.
        found.retain(|(key, _)| key.is_empty());
        periods.extend(found);
        return Ok(periods);
    }
    if found.len() > MAX_CATEGORIES {
        let mut largest: Vec<Dec> = sizes.values().copied().collect();
        largest.sort_by(|a, b| b.cmp(a));
        let least = largest.get(MAX_CATEGORIES.saturating_sub(1)).copied();
        let least = least.unwrap_or(Dec::ZERO);
        found.retain(|(key, _)| sizes.get(key).is_some_and(|size| *size >= least));
        found.truncate(MAX_CATEGORIES);
        notes.push(format!("큰 순서로 {MAX_CATEGORIES}개만 보입니다."));
    }
    Ok(found)
}

fn series_id(key: &(Value, Option<i64>)) -> String {
    let currency = key.1.map(|id| id.to_string()).unwrap_or_default();
    format!("{}|{currency}", key_of(&key.0))
}

fn text(
    tx: &mut Tx,
    view: &ListView,
    chart: &ChartView,
    value: Dec,
    currency: Option<i64>,
) -> Res<String> {
    match &chart.sum {
        Some(path) => format::sums_text(tx, &view.model, path, &[Sum { value, currency }]),
        None => Ok(format!("{}건", value.grouped(0))),
    }
}
