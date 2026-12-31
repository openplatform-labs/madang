use super::*;
use crate::matching;
use app_base::partner;
use mcalc::ageing::Ageing;

pub(super) fn screens(s: &mut Screens) {
    s.report(
        view("account.receivable", "채권 연령표", receivable)
            .note("받을 돈이 기한에서 며칠 지났는지 거래처마다 보여 줍니다.")
            .param(on_param())
            .shortcuts(periods::days_on),
    );
    s.report(
        view("account.payable", "채무 연령표", payable)
            .note("줄 돈이 기한에서 며칠 지났는지 거래처마다 보여 줍니다.")
            .param(on_param())
            .shortcuts(periods::days_on),
    );
}

fn on_param() -> Param {
    Param::date("on", "기준일")
        .required()
        .default_with(this_day)
        .help("이날까지 전기되고 맞춘 것만 셉니다.")
}

fn receivable(tx: &mut Tx, params: &Vals) -> Res<Report> {
    run(tx, params, account::RECEIVABLE)
}

fn payable(tx: &mut Tx, params: &Vals) -> Res<Report> {
    run(tx, params, account::PAYABLE)
}

fn run(tx: &mut Tx, params: &Vals, kind: &str) -> Res<Report> {
    let books = Books::of(tx)?;
    let on = date_of(params, "on").unwrap_or(tx.today());
    let own = books
        .posted()
        .and(field("account_type").eq(kind))
        .and(field("date").le(on));
    let mut found: BTreeMap<Option<i64>, (Ageing, Vec<i64>)> = BTreeMap::new();
    for (line, amount) in open_on(tx, own, on)? {
        let amount = if kind == account::PAYABLE {
            amount.neg()?
        } else {
            amount
        };
        let partner = tx.link(LINE, line, "partner_id")?;
        let due = match entry::held::day(tx, line)? {
            Some(due) => due,
            // What is held back isn't late before somebody has said when it is due.
            None if tx.text(LINE, line, "kind")? == "due" => on,
            None => tx.date(LINE, line, "date")?.unwrap_or(on),
        };
        let (ageing, lines) = found.entry(partner).or_default();
        ageing.add(due, amount, on)?;
        lines.push(line);
    }
    let mut report = Report::new(vec![
        ReportColumn::text("거래처"),
        ReportColumn::money("기한 전"),
        ReportColumn::money("1~30일"),
        ReportColumn::money("31~60일"),
        ReportColumn::money("61~90일"),
        ReportColumn::money("91~120일"),
        ReportColumn::money("120일 넘음"),
        ReportColumn::money("합계"),
    ]);
    let mut named = Vec::new();
    for (partner, (ageing, ids)) in found {
        let label = match partner {
            Some(partner) => tx.label(partner::MODEL, partner)?,
            None => String::new(),
        };
        named.push((label, ageing, ids));
    }
    // The largest amounts first: that is where a call is worth the most.
    named.sort_by(|(one, a, _), (other, b, _)| b.total.cmp(&a.total).then(one.cmp(other)));
    let mut totals = [Dec::ZERO; 7];
    let mut others = [Dec::ZERO; 7];
    for (place, (label, ageing, ids)) in named.iter().enumerate() {
        let amounts = columns(ageing);
        add(&mut totals, &amounts)?;
        if place >= MOST {
            add(&mut others, &amounts)?;
        } else {
            let own = field("id").is_in(ids.clone());
            let mut row = ReportRow::new(books.row(label, &amounts)).opens(lines(own, label));
            if ageing
                .up_to_90
                .add(ageing.up_to_120)?
                .add(ageing.older)?
                .is_positive()
            {
                row = row.tone(Tone::Warn);
            }
            report.row(row);
        }
    }
    others_row(&mut report, books, named.len(), &others);
    report.totals = books.row("합계", &totals);
    if !report.rows.is_empty() {
        report.chart = Some(ReportChart {
            kind: ChartKind::Bar,
            title: "거래처별 합계".to_string(),
            names: 0,
            values: vec![7],
        });
    }
    Ok(report)
}

/// The lines among these that were open on this day, with what was open: that is what is open now, and what was
/// matched since.
fn open_on(tx: &mut Tx, own: Domain, on: Date) -> Res<Vec<(i64, Dec)>> {
    let mut open: BTreeMap<i64, Dec> = BTreeMap::new();
    for line in tx.search(LINE, own.clone().and(field("is_open").eq(true)))? {
        open.insert(line, tx.dec(LINE, line, "residual")?);
    }
    let later = field("date")
        .gt(on)
        .and(field("company_id").eq(tx.company()));
    let mut since: BTreeMap<i64, Dec> = BTreeMap::new();
    for matched in tx.search(matching::MODEL, later)? {
        let amount = tx.dec(matching::MODEL, matched, "amount")?;
        for (name, amount) in [("debit_line_id", amount), ("credit_line_id", amount.neg()?)] {
            if let Some(line) = tx.link(matching::MODEL, matched, name)? {
                let sum = since.entry(line).or_default();
                *sum = sum.add(amount)?;
            }
        }
    }
    let ids: Vec<i64> = since.keys().copied().collect();
    for line in tx.search(LINE, own.and(field("id").is_in(ids)))? {
        let more = since.get(&line).copied().unwrap_or(Dec::ZERO);
        let sum = open.entry(line).or_default();
        *sum = sum.add(more)?;
    }
    open.retain(|_, amount| !amount.is_zero());
    Ok(open.into_iter().collect())
}

fn columns(ageing: &Ageing) -> [Dec; 7] {
    [
        ageing.not_due,
        ageing.up_to_30,
        ageing.up_to_60,
        ageing.up_to_90,
        ageing.up_to_120,
        ageing.older,
        ageing.total,
    ]
}
