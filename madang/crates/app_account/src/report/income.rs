use super::periods::Span;
use super::*;

/// The types of accounts one after the other, and the result that is shown after them.
const PARTS: [(&str, &str, &str); 6] = [
    ("revenue", "매출액", ""),
    ("cost_of_sales", "매출원가", "매출총이익"),
    ("expense", "판매비와관리비", "영업이익"),
    ("other_income", "영업외수익", ""),
    ("other_expense", "영업외비용", "세금 내기 전 이익"),
    ("income_tax", "법인세비용", "순이익"),
];

/// What `compare` may be.
pub const WAYS: [(&str, &str); 4] = [
    ("months", "달마다"),
    ("quarters", "분기마다"),
    ("before", "바로 앞 기간과"),
    ("year", "지난해 같은 때와"),
];

/// More columns than a year has months don't fit beside each other.
const MOST_PIECES: usize = 12;

pub(super) fn screens(s: &mut Screens) {
    s.report(
        view("account.income", "손익계산서", run)
            .param(since_param())
            .param(until_param())
            .param(
                Param::choice("compare", "비교", &WAYS)
                    .required()
                    .default("months"),
            )
            .shortcuts(periods::spans),
    );
}

/// What stands in the last column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Last {
    /// All of the columns before.
    Sum,
    /// By how much the first column is more than the second.
    Change,
    Nothing,
}

/// The columns, each with its days.
struct Layout {
    columns: Vec<(String, Span)>,
    last: Last,
}

/// A column of the statement: the lines that it is about, and what they come to by account.
struct Figures {
    label: String,
    lines: Domain,
    balances: BTreeMap<i64, Dec>,
}

fn run(tx: &mut Tx, params: &Vals) -> Res<Report> {
    by_periods(tx, params, Domain::All)
}

/// The income statement with a column for each period, as `since`, `until` and `compare` of the params say, of the lines
/// for which this holds. For reports of other modules on a part of the company.
pub fn by_periods(tx: &mut Tx, params: &Vals, only: Domain) -> Res<Report> {
    let books = Books::of(tx)?;
    let (since, until) = period(tx, params)?;
    let whole = Span { since, until };
    let own = books.posted().and(only);
    let accounts = accounts(tx)?;
    let months = Months::of(tx, own.clone().and(whole.condition()))?;
    let layout = layout(&accounts, &months, whole, &params.text("compare"))?;
    let mut columns = Vec::new();
    for (label, span) in &layout.columns {
        let is_part = span.since >= whole.since && span.until <= whole.until;
        let balances = if is_part {
            let first = span.since.month_start();
            months.sum(|month| month >= first && month <= span.until)?
        } else {
            balances(tx, own.clone().and(span.condition()))?
        };
        columns.push(Figures {
            label: label.clone(),
            lines: own.clone().and(span.condition()),
            balances,
        });
    }
    let all = own.and(whole.condition());
    let (last, label) = (layout.last, "합계");
    let mut report = table(books, &accounts, &columns, last, label, &all)?;
    report.note = match layout.columns.as_slice() {
        [(_, now), (_, other)] if layout.last == Last::Change => {
            format!("{}, 비교 {}", days(now), days(other))
        }
        _ => days(&whole),
    };
    Ok(report)
}

/// The income statement of one period with a column for each part of the company, such as its segments. The lines say by a
/// many2one which part they are of, and are gone through once.
pub struct Split {
    books: Books,
    whole: Span,
    by: String,
    accounts: Vec<Account>,
    found: BTreeMap<Option<i64>, BTreeMap<i64, Dec>>,
}

/// A column: the records in the field, and `None` for the lines that have none there.
#[derive(Debug, Clone)]
pub struct Part {
    pub label: String,
    pub keys: Vec<Option<i64>>,
}

impl Split {
    /// From `since` until `until` of the params.
    pub fn of(tx: &mut Tx, params: &Vals, by: &str) -> Res<Split> {
        let books = Books::of(tx)?;
        let (since, until) = period(tx, params)?;
        let whole = Span { since, until };
        let accounts = accounts(tx)?;
        let mut found: BTreeMap<Option<i64>, BTreeMap<i64, Dec>> = BTreeMap::new();
        let domain = books.posted().and(whole.condition()).and(is_result());
        for group in tx.group(LINE, domain, &[by, "account_id"], &["debit", "credit"])? {
            if let ([part, Value::Ref(account)], [debit, credit]) =
                (group.keys.as_slice(), group.sums.as_slice())
            {
                let own = found.entry(part.as_ref_id()).or_default();
                own.insert(*account, debit.sub(*credit)?);
            }
        }
        Ok(Split {
            books,
            whole,
            by: by.to_string(),
            accounts,
            found,
        })
    }

    /// The records that have an amount, and `None` if lines without one do. With each how much has gone through its
    /// accounts, to tell the big ones from the small ones.
    pub fn sizes(&self) -> Res<Vec<(Option<i64>, Dec)>> {
        let mut found = Vec::new();
        for (key, own) in &self.found {
            let mut size = Dec::ZERO;
            for amount in own.values() {
                size = size.add(amount.abs()?)?;
            }
            if !size.is_zero() {
                found.push((*key, size));
            }
        }
        Ok(found)
    }

    /// The days that it is about.
    pub fn days(&self) -> (Date, Date) {
        (self.whole.since, self.whole.until)
    }

    /// `all` are the lines that the last column is about, and `sum` is what it is called.
    pub fn report(&self, parts: &[Part], all: Domain, sum: &str) -> Res<Report> {
        let whole = self.books.posted().and(self.whole.condition());
        let mut columns = Vec::new();
        for part in parts {
            let mut balances = BTreeMap::new();
            for key in &part.keys {
                for (account, amount) in self.found.get(key).into_iter().flatten() {
                    let sum = balances.entry(*account).or_insert(Dec::ZERO);
                    *sum = sum.add(*amount)?;
                }
            }
            let ids: Vec<i64> = part.keys.iter().flatten().copied().collect();
            let mut own = field(&self.by).is_in(ids);
            if part.keys.contains(&None) {
                own = own.or(field(&self.by).is_empty());
            }
            columns.push(Figures {
                label: part.label.clone(),
                lines: whole.clone().and(own),
                balances,
            });
        }
        let all = whole.and(all);
        let accounts = &self.accounts;
        let mut report = table(self.books, accounts, &columns, Last::Sum, sum, &all)?;
        report.note = days(&self.whole);
        Ok(report)
    }
}

/// The rows, the same for all ways to cut the columns. `all` are the lines of the columns together.
fn table(
    books: Books,
    accounts: &[Account],
    columns: &[Figures],
    last: Last,
    last_label: &str,
    all: &Domain,
) -> Res<Report> {
    let mut report = Report::new(headings(columns, last, last_label));
    let count = columns.len();
    let mut result = vec![Dec::ZERO; count];
    for (kind, title, sum_title) in PARTS {
        let is_income = matches!(kind, "revenue" | "other_income");
        let mut sums = vec![Dec::ZERO; count];
        let mut rows = Vec::new();
        for account in accounts.iter().filter(|account| account.kind == kind) {
            let mut amounts = Vec::new();
            for column in columns {
                let balance = column.balances.get(&account.id);
                let balance = balance.copied().unwrap_or(Dec::ZERO);
                amounts.push(if is_income { balance.neg()? } else { balance });
            }
            if amounts.iter().all(|amount| amount.is_zero()) {
                continue;
            }
            add(&mut sums, &amounts)?;
            let label = format!("{INDENT}{}", account.label);
            let cells = row(books, last, &label, &amounts, true)?;
            let own = field("account_id").eq(account.id);
            rows.push(opening(cells, columns, all, own, &account.label));
        }
        let head = row(books, last, title, &sums, false)?.tone(Tone::Info);
        let own = field("account_type").eq(kind);
        report.row(opening(head, columns, all, own, title));
        for row in rows {
            report.row(row);
        }
        if is_income {
            add(&mut result, &sums)?;
        } else {
            let mut less = Vec::new();
            for sum in &sums {
                less.push(sum.neg()?);
            }
            add(&mut result, &less)?;
        }
        if !sum_title.is_empty() {
            report.row(row(books, last, sum_title, &result, false)?.tone(Tone::Good));
        }
    }
    Ok(report)
}

fn days(span: &Span) -> String {
    format!("{} ~ {}", span.since.korean(), span.until.korean())
}

fn layout(accounts: &[Account], months: &Months, whole: Span, way: &str) -> Res<Layout> {
    let step = match way {
        "months" => 1,
        "quarters" => 3,
        _ => 0,
    };
    // One month alone says more beside the month before.
    if step == 0 || whole.pieces(step)?.len() < 2 {
        let other = if way == "year" {
            whole.moved(-12)?
        } else {
            whole.before()?
        };
        let (now, before) = match (whole.name(), other.name()) {
            (Some(now), Some(before)) => (now, before),
            _ => ("이 기간".to_string(), "비교 기간".to_string()),
        };
        return Ok(Layout {
            columns: vec![(now, whole), (before, other)],
            last: Last::Change,
        });
    }
    let mut pieces = Vec::new();
    for wide in [1, 3, 12] {
        if wide >= step && (pieces.is_empty() || pieces.len() > MOST_PIECES) {
            pieces = used(accounts, months, whole, whole.pieces(wide)?);
        }
    }
    if pieces.len() > MOST_PIECES {
        pieces = vec![whole];
    }
    let last = match pieces.len() {
        1 => Last::Nothing,
        _ => Last::Sum,
    };
    let columns = pieces.iter().map(|span| (span.text(), *span)).collect();
    Ok(Layout { columns, last })
}

/// Without the pieces before the first entry and after the last one.
fn used(accounts: &[Account], months: &Months, whole: Span, pieces: Vec<Span>) -> Vec<Span> {
    let is_result = |id: i64| accounts.iter().any(|it| it.id == id && it.is_result());
    let of_results = months.0.keys().filter(|(_, account)| is_result(*account));
    let known: Vec<Date> = of_results.map(|(month, _)| *month).collect();
    let (Some(first), Some(last)) = (known.iter().min(), known.iter().max()) else {
        return vec![whole];
    };
    let is_used = |span: &Span| span.until >= *first && span.since <= last.month_end();
    pieces.into_iter().filter(is_used).collect()
}

fn headings(columns: &[Figures], last: Last, last_label: &str) -> Vec<ReportColumn> {
    let mut found = vec![ReportColumn::text("과목")];
    found.extend(columns.iter().map(|own| ReportColumn::money(&own.label)));
    match last {
        Last::Sum => found.push(ReportColumn::money(last_label)),
        Last::Change => found.push(ReportColumn::money("늘고 줄음")),
        Last::Nothing => {}
    }
    found
}

fn row(books: Books, last: Last, label: &str, amounts: &[Dec], is_account: bool) -> Res<ReportRow> {
    let mut cells = vec![text(label)];
    for amount in amounts {
        cells.push(if is_account {
            books.money_if_any(*amount)
        } else {
            books.money(*amount)
        });
    }
    let last = match last {
        Last::Sum => Some(Dec::sum(amounts)?),
        Last::Change => match amounts {
            [now, before] => Some(now.sub(*before)?),
            _ => None,
        },
        Last::Nothing => None,
    };
    cells.extend(last.map(|amount| books.money(amount)));
    Ok(ReportRow::new(cells))
}

/// The row opens the lines of all columns, and a figure those of its own.
fn opening(
    row: ReportRow,
    columns: &[Figures],
    all: &Domain,
    own: Domain,
    title: &str,
) -> ReportRow {
    let mut row = row.opens(lines(all.clone().and(own.clone()), title));
    for (place, column) in columns.iter().enumerate() {
        let title = format!("{title} · {}", column.label);
        let within = lines(column.lines.clone().and(own.clone()), &title);
        row = row.cell_opens(place.saturating_add(1), within);
    }
    row
}
