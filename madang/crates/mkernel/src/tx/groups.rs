use super::Tx;
use super::order::compare;
use crate::build::{SortText, sort_keys};
use crate::def::kind::Kind;
use crate::def::registry::{FieldDef, ModelDef, SortKey, Step};
use crate::domain::{Domain, field};
use crate::store::Seen;
use crate::value::Value;
use mbase::{Date, DateTime, Dec, Error, Res, Zone};
use std::collections::BTreeMap;

/// Records with the same values in the fields that they are grouped by.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// The common values. A date or time is the start of its period.
    pub keys: Vec<Value>,
    /// The same for people. Empty for an empty value.
    pub labels: Vec<String>,
    pub count: usize,
    /// One for each field that was asked for.
    pub sums: Vec<Dec>,
    /// Finds the records of the group.
    pub domain: Domain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Period {
    Day,
    Week,
    Month,
    Quarter,
    Year,
}

/// One thing to group by.
struct By<'r> {
    path: &'r str,
    steps: Vec<Step>,
    def: &'r FieldDef,
    period: Option<Period>,
    order: Vec<SortKey>,
}

struct Sums {
    /// One of the records.
    first: i64,
    count: usize,
    sums: Vec<Dec>,
    order: Vec<Value>,
}

impl Sums {
    fn new(first: i64, columns: usize) -> Sums {
        Sums {
            first,
            count: 0,
            sums: vec![Dec::ZERO; columns],
            order: Vec::new(),
        }
    }
}

/// Gives each different value a number, so that no record needs a list of its own values.
#[derive(Default)]
struct Numbers<'s> {
    known: BTreeMap<Seen<'s>, usize>,
}

impl<'s> Numbers<'s> {
    fn of(&mut self, value: Seen<'s>) -> usize {
        if let Some(number) = self.known.get(&value) {
            return *number;
        }
        let next = self.known.len();
        self.known.insert(value, next);
        next
    }

    /// By their numbers.
    fn values(self) -> Vec<Value> {
        let mut pairs: Vec<(Seen, usize)> = self.known.into_iter().collect();
        pairs.sort_by_key(|(_, number)| *number);
        pairs.iter().map(|(value, _)| value.value()).collect()
    }
}

impl By<'_> {
    /// The start of the period that a date is in, or `None` where nothing has a period.
    fn start_of(&self, value: Seen, zone: Zone) -> Res<Option<Seen<'static>>> {
        let Some(period) = self.period else {
            return Ok(None);
        };
        Ok(match value {
            Seen::Date(date) => Some(Seen::Date(period.start(date)?)),
            Seen::DateTime(at) => {
                let start = period.start(at.date_in(zone))?;
                // The first day of all may begin before the first moment that there is.
                let start = DateTime::start_of(start, zone).unwrap_or(at);
                Some(Seen::DateTime(start))
            }
            _ => None,
        })
    }
}

impl<'a> Tx<'a> {
    /// Counts and sums the readable matches by the values of `by`: paths such as `partner_id` or, for dates, with a
    /// period such as `date:month` (`day`, `week`, `month`, `quarter`, `year`). Groups come in the order of their
    /// values. Amounts are added up as they are, so group by currency too if there may be several.
    pub fn group(
        &mut self,
        model: &str,
        domain: Domain,
        by: &[&str],
        sums: &[&str],
    ) -> Res<Vec<Group>> {
        let model = self.reg.model(model)?;
        let mut ways = Vec::new();
        for text in by {
            ways.push(self.parse_by(model, text)?);
        }
        let mut columns = Vec::new();
        for path in sums {
            columns.push(self.number_path(model, path)?);
        }
        let mut order: Vec<SortKey> = Vec::new();
        order.extend(ways.iter().flat_map(|way| way.order.iter().cloned()));
        let mut rows = self.collect(model, &domain, &ways, &columns)?;
        let steps: Vec<Step> = order.iter().flat_map(|key| key.path.clone()).collect();
        self.make_ready(&steps)?;
        for (_, sums) in &mut rows {
            for key in &order {
                sums.order.push(self.sort_value(key, sums.first)?);
            }
        }
        rows.sort_by(|(keys, a), (other, b)| {
            let a = a.order.iter().map(Seen::of);
            let b = b.order.iter().map(Seen::of);
            compare(&order, a, b).then_with(|| keys.cmp(other))
        });
        let mut groups = Vec::new();
        for (keys, sums) in rows {
            let mut labels = Vec::new();
            let mut parts = vec![domain.clone()];
            for (way, key) in ways.iter().zip(keys.iter()) {
                labels.push(match (way.period, date_of(key, self)) {
                    (Some(period), Some(start)) => period.label(start),
                    _ => self.shown(way.def, key)?,
                });
                parts.push(self.group_domain(way, key)?);
            }
            groups.push(Group {
                keys,
                labels,
                count: sums.count,
                sums: sums.sums,
                domain: Domain::And(parts),
            });
        }
        Ok(groups)
    }

    /// The matches by their values, with a sum for each column.
    fn collect(
        &mut self,
        model: &ModelDef,
        domain: &Domain,
        ways: &[By],
        columns: &[Vec<Step>],
    ) -> Res<Vec<(Vec<Value>, Sums)>> {
        let paths: Vec<&Vec<Step>> = ways
            .iter()
            .map(|way| &way.steps)
            .chain(columns.iter())
            .collect();
        let steps: Vec<Step> = paths.iter().flat_map(|path| path.iter().copied()).collect();
        self.make_ready(&steps)?;
        let ids = self.matches_of(model, domain, false)?;
        let mut computed = Vec::new();
        let mut empty = Vec::new();
        for path in &paths {
            computed.push(self.computed(path, &ids, |tx, id| tx.value_seen(path, id))?);
            let last = path.last().map(|last| self.reg.def(last.field));
            empty.push(
                last.transpose()?
                    .map_or(Value::Null, |def| def.kind.empty()),
            );
        }
        let guards = self.make_ready(&steps)?;
        let sight = self.sight(&guards, ids.len());
        let zone = self.zone();
        let mut routes = Vec::new();
        for (path, computed) in paths.iter().zip(&computed) {
            routes.push(sight.route(path, computed.as_deref(), false)?);
        }

        let mut sums = routes.split_off(ways.len().min(routes.len()));

        let mut numbers: Vec<Numbers> = ways.iter().map(|_| Numbers::default()).collect();
        // The place of each group by the numbers of its values.
        let mut places: BTreeMap<Vec<usize>, usize> = BTreeMap::new();
        let mut groups: Vec<(Vec<Value>, Sums)> = Vec::new();
        let mut own: Vec<usize> = Vec::new();
        let rows = self.store.table(model.no)?.rows_of(&ids);
        for (place, (id, row)) in rows.into_iter().enumerate() {
            own.clear();
            let ways = ways.iter().zip(&mut numbers);
            for ((way, numbers), (route, empty)) in ways.zip(routes.iter_mut().zip(&empty)) {
                let value = route.read(place, row).unwrap_or(Seen::of(empty));
                let start = way.start_of(value, zone)?;
                own.push(numbers.of(start.unwrap_or(value)));
            }
            let next = groups.len();
            let at = places.get(&own).copied().unwrap_or(next);
            if at == next {
                places.insert(own.clone(), next);
                groups.push((Vec::new(), Sums::new(id, columns.len())));
            }
            if let Some((_, group)) = groups.get_mut(at) {
                group.count = group.count.saturating_add(1);
                for (sum, route) in group.sums.iter_mut().zip(&mut sums) {
                    *sum = match route.read(place, row) {
                        Some(Seen::Dec(value)) => sum.add(value)?,
                        Some(Seen::Int(value)) => sum.add(Dec::from_int(value)?)?,
                        _ => continue,
                    };
                }
            }
        }
        let values: Vec<Vec<Value>> = numbers.into_iter().map(|it| it.values()).collect();
        for (own, at) in places {
            if let Some((keys, _)) = groups.get_mut(at) {
                for (values, number) in values.iter().zip(own) {
                    keys.extend(values.get(number).cloned());
                }
            }
        }
        Ok(groups)
    }

    fn parse_by<'t>(&mut self, model: &ModelDef, text: &'t str) -> Res<By<'t>>
    where
        'a: 't,
    {
        let (path, period) = match text.split_once(':') {
            Some((path, period)) => (path, Some(Period::parse(period)?)),
            None => (text, None),
        };
        let steps = self.visible_steps(model.no, path)?;
        let mut last = None;
        for step in &steps {
            let def = self.reg.def(step.field)?;
            if def.kind.is_x2many() {
                return Err(Error::Bug(format!(
                    "{path} has several values, so nothing can be grouped by it"
                )));
            }
            last = Some(def);
        }
        let def = last.ok_or_else(|| Error::Bug("empty path".to_string()))?;
        let is_date = matches!(def.kind, Kind::Date | Kind::DateTime);
        if period.is_some() && !is_date {
            return Err(Error::Bug(format!(
                "{path} is not a date, so it has no periods"
            )));
        }
        let text = SortText {
            model: model.no,
            text: path,
        };
        let id = self.reg.way(model.no, "id")?.steps;
        let mut order = sort_keys(self.reg, text)?;
        order.retain(|key| key.path != id);
        Ok(By {
            path,
            steps,
            def,
            // Two moments are hardly ever the same.
            period: period.or((def.kind == Kind::DateTime).then_some(Period::Day)),
            order,
        })
    }

    fn number_path(&mut self, model: &ModelDef, path: &str) -> Res<Vec<Step>> {
        let steps = self.visible_steps(model.no, path)?;
        for (place, step) in steps.iter().rev().enumerate() {
            let def = self.reg.def(step.field)?;
            if (place == 0 && !def.kind.is_number()) || def.kind.is_x2many() {
                return Err(Error::Bug(format!("{path} can't be summed")));
            }
        }
        Ok(steps)
    }

    fn group_domain(&self, way: &By, key: &Value) -> Res<Domain> {
        let (Some(period), Some(start)) = (way.period, date_of(key, self)) else {
            return Ok(field(way.path).eq(key.clone()));
        };
        let from = field(way.path).ge(key.clone());
        // Nothing comes after the period of the last day that there is.
        let Ok(end) = period.next(start) else {
            return Ok(from);
        };
        let end = match key {
            Value::DateTime(_) => match DateTime::start_of(end, self.zone()) {
                Ok(end) => Value::DateTime(end),
                Err(_) => return Ok(from),
            },
            _ => Value::Date(end),
        };
        Ok(from.and(field(way.path).lt(end)))
    }
}

fn date_of(value: &Value, tx: &Tx) -> Option<Date> {
    match value {
        Value::Date(date) => Some(*date),
        Value::DateTime(at) => Some(at.date_in(tx.zone())),
        _ => None,
    }
}

impl Period {
    fn parse(text: &str) -> Res<Period> {
        Ok(match text {
            "day" => Period::Day,
            "week" => Period::Week,
            "month" => Period::Month,
            "quarter" => Period::Quarter,
            "year" => Period::Year,
            _ => return Err(Error::Bug(format!("{text} is not a period"))),
        })
    }

    /// The first day of the period that the date is in. Weeks start on Monday.
    fn start(&self, date: Date) -> Res<Date> {
        let month = i32::try_from(date.month()).map_err(|_| Error::Overflow)?;
        let back = match self {
            Period::Day => return Ok(date),
            Period::Week => {
                let weekday = i32::try_from(date.weekday()).map_err(|_| Error::Overflow)?;
                return date.add_days(1_i32.saturating_sub(weekday));
            }
            Period::Month => 0,
            Period::Quarter => month.saturating_sub(1).wrapping_rem(3),
            Period::Year => month.saturating_sub(1),
        };
        date.month_start().add_months(back.saturating_neg())
    }

    fn next(&self, start: Date) -> Res<Date> {
        match self {
            Period::Day => start.add_days(1),
            Period::Week => start.add_days(7),
            Period::Month => start.add_months(1),
            Period::Quarter => start.add_months(3),
            Period::Year => start.add_months(12),
        }
    }

    fn label(&self, start: Date) -> String {
        let (year, month, _) = start.ymd();
        match self {
            Period::Day => start.korean(),
            Period::Week => format!("{} 주", start.korean()),
            Period::Month => format!("{year}년 {month}월"),
            Period::Quarter => {
                let quarter = month.saturating_add(2).checked_div(3).unwrap_or(1);
                format!("{year}년 {quarter}분기")
            }
            Period::Year => format!("{year}년"),
        }
    }
}
