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

const WAYS: [(&str, &str); 4] = [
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

fn run(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let books = Books::of(tx)?;
    let (since, until) = period(tx, params)?;
    let whole = Span { since, until };
    let accounts = accounts(tx)?;
    let months = Months::of(tx, books.posted().and(whole.condition()))?;
    let layout = layout(&accounts, &months, whole, &params.text("compare"))?;
    let mut found = Vec::new();
    for (_, span) in &layout.columns {
        let is_part = span.since >= whole.since && span.until <= whole.until;
        found.push(if is_part {
            let first = span.since.month_start();
            months.sum(|month| month >= first && month <= span.until)?
        } else {
            balances(tx, books.posted().and(span.condition()))?
        });
    }
    let mut report = Report::new(headings(&layout));
    let count = layout.columns.len();
    let mut result = vec![Dec::ZERO; count];
    for (kind, title, sum_title) in PARTS {
        let is_income = matches!(kind, "revenue" | "other_income");
        let mut sums = vec![Dec::ZERO; count];
        let mut rows = Vec::new();
        for account in accounts.iter().filter(|account| account.kind == kind) {
            let mut amounts = Vec::new();
            for balances in &found {
                let balance = balances.get(&account.id).copied().unwrap_or(Dec::ZERO);
                amounts.push(if is_income { balance.neg()? } else { balance });
            }
            if amounts.iter().all(|amount| amount.is_zero()) {
                continue;
            }
            add(&mut sums, &amounts)?;
            let own = books.posted().and(field("account_id").eq(account.id));
            let label = format!("{INDENT}{}", account.label);
            let cells = row(books, &layout, &label, &amounts, true)?;
            rows.push(opening(cells, &layout, whole, own, &account.label));
        }
        let own = books.posted().and(field("account_type").eq(kind));
        let head = row(books, &layout, title, &sums, false)?.tone(Tone::Info);
        report.row(opening(head, &layout, whole, own, title));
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
            report.row(row(books, &layout, sum_title, &result, false)?.tone(Tone::Good));
        }
    }
    report.note = match layout.columns.as_slice() {
        [(_, now), (_, other)] if layout.last == Last::Change => {
            format!("{}, 비교 {}", days(now), days(other))
        }
        _ => days(&whole),
    };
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

fn headings(layout: &Layout) -> Vec<ReportColumn> {
    let mut columns = vec![ReportColumn::text("과목")];
    let labels = layout.columns.iter().map(|(label, _)| label);
    columns.extend(labels.map(|label| ReportColumn::money(label)));
    match layout.last {
        Last::Sum => columns.push(ReportColumn::money("합계")),
        Last::Change => columns.push(ReportColumn::money("늘고 줄음")),
        Last::Nothing => {}
    }
    columns
}

fn row(
    books: Books,
    layout: &Layout,
    label: &str,
    amounts: &[Dec],
    is_account: bool,
) -> Res<ReportRow> {
    let mut cells = vec![text(label)];
    for amount in amounts {
        cells.push(if is_account {
            books.money_if_any(*amount)
        } else {
            books.money(*amount)
        });
    }
    let last = match layout.last {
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

/// The row opens the lines of all days, and a figure those of its own.
fn opening(row: ReportRow, layout: &Layout, whole: Span, own: Domain, title: &str) -> ReportRow {
    let mut row = row.opens(lines(own.clone().and(whole.condition()), title));
    for (place, (label, span)) in layout.columns.iter().enumerate() {
        let title = format!("{title} · {label}");
        let within = lines(own.clone().and(span.condition()), &title);
        row = row.cell_opens(place.saturating_add(1), within);
    }
    row
}
