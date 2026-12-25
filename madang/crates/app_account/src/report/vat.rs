use super::*;
use crate::tax;

pub(super) fn screens(s: &mut Screens) {
    s.report(
        view("account.vat", "부가세 집계", run)
            .note("전기한 전표의 세금 줄을 모읍니다. 환불은 뺀 금액입니다.")
            .param(
                Param::date("since", "시작일")
                    .required()
                    .default_with(this_quarter),
            )
            .param(
                Param::date("until", "종료일")
                    .required()
                    .default_with(periods::quarter_end),
            )
            .shortcuts(periods::spans),
    );
}

/// VAT is declared for quarters of the calendar, whatever the fiscal year is.
fn this_quarter(tx: &mut Tx) -> Res<Input> {
    Ok(periods::quarter_start(tx.today())?.into())
}

const SIDES: [(&str, &str); 2] = [("sale", "매출"), ("purchase", "매입")];

fn run(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let books = Books::of(tx)?;
    let (since, until) = period(tx, params)?;
    let taxed = books
        .posted()
        .and(field("tax_id").is_set())
        .and(field("date").ge(since))
        .and(field("date").le(until));
    let mut report = Report::new(vec![
        ReportColumn::text("구분"),
        ReportColumn::text("신고"),
        ReportColumn::text("세금"),
        ReportColumn::money("과세표준"),
        ReportColumn::money("세액"),
        ReportColumn::number("건수").digits(0).hide_narrow(),
    ]);
    let found = by_tax(tx, &taxed)?;
    let mut owed = Dec::ZERO;
    for (side, title) in SIDES {
        let sum = add_side(tx, &mut report, books, &taxed, &found, (side, title))?;
        owed = if side == "sale" { sum } else { owed.sub(sum)? };
    }
    let words = if owed.is_negative() {
        "돌려받을 세액"
    } else {
        "낼 세액"
    };
    let cells = vec![
        text(words),
        ReportCell::Blank,
        ReportCell::Blank,
        ReportCell::Blank,
        books.money(owed.abs()?),
        ReportCell::Blank,
    ];
    let all = taxed.and(field("tax_id.vat").ne("none"));
    report.row(
        ReportRow::new(cells)
            .tone(Tone::Good)
            .opens(lines(all, words)),
    );
    Ok(report)
}

/// The base, the balance and the number of lines of each tax.
type ByTax = BTreeMap<i64, (Dec, Dec, usize)>;

fn by_tax(tx: &mut Tx, taxed: &Domain) -> Res<ByTax> {
    let mut found = BTreeMap::new();
    for group in tx.group(LINE, taxed.clone(), &["tax_id"], &["tax_base", "balance"])? {
        if let (Some(tax), [base, balance]) = (
            group.keys.first().and_then(|key| key.as_ref_id()),
            group.sums.as_slice(),
        ) {
            found.insert(tax, (*base, *balance, group.count));
        }
    }
    Ok(found)
}

/// The taxes of the sales or of the purchases, and what is declared of them.
fn add_side(
    tx: &mut Tx,
    report: &mut Report,
    books: Books,
    taxed: &Domain,
    found: &ByTax,
    (side, title): (&str, &str),
) -> Res<Dec> {
    let (mut bases, mut sum) = (Dec::ZERO, Dec::ZERO);
    let used = Query::new(field("use").eq(side)).archived();
    for id in tx.page(tax::MODEL, &used)? {
        let Some((base, balance, count)) = found.get(&id).copied() else {
            continue;
        };
        // A sale is a credit.
        let (base, amount) = if side == "sale" {
            (base.neg()?, balance.neg()?)
        } else {
            (base, balance)
        };
        let name = tx.text(tax::MODEL, id, "name")?;
        let declared = tx.text(tax::MODEL, id, "vat")?;
        let own = taxed.clone().and(field("tax_id").eq(id));
        let cells = vec![
            text(title),
            declared_as(&declared),
            text(&name),
            books.money(base),
            books.money(amount),
            ReportCell::Number(Dec::from_int(i64::try_from(count).unwrap_or(i64::MAX))?),
        ];
        report.row(ReportRow::new(cells).opens(lines(own, &format!("{title} {name}"))));
        if declared != "none" {
            bases = bases.add(base)?;
            sum = sum.add(amount)?;
        }
    }
    let own = taxed
        .clone()
        .and(field("tax_id.use").eq(side))
        .and(field("tax_id.vat").ne("none"));
    let cells = vec![
        text(&format!("{title} 계")),
        ReportCell::Blank,
        ReportCell::Blank,
        books.money(bases),
        books.money(sum),
        ReportCell::Blank,
    ];
    let row = ReportRow::new(cells).tone(Tone::Info);
    report.row(row.opens(lines(own, &format!("{title} 세금"))));
    Ok(sum)
}

fn declared_as(key: &str) -> ReportCell {
    let found = tax::VAT.iter().find(|(known, _)| *known == key);
    let label = found.map_or("", |(_, label)| *label);
    text(label)
}
