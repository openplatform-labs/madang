use super::ledger::Ledger;
use super::periods::Span;
use super::*;
use app_base::partner;

const SIDES: [(&str, &str); 2] = [("receivable", "받을 돈"), ("payable", "줄 돈")];

pub(super) fn screens(s: &mut Screens) {
    s.report(
        view("account.partners", "거래처 원장", run)
            .note("거래처를 고르면 거래를 하나씩, 고르지 않으면 거래처마다 한 줄로 보여 줍니다. 줄을 누르면 그 거래처의 거래가 나옵니다.")
            .param(
                Param::choice("side", "무엇을", &SIDES)
                    .required()
                    .default("receivable"),
            )
            .param(Param::record("partner", "거래처", partner::MODEL).placeholder("모든 거래처"))
            .param(since_param())
            .param(until_param())
            .shortcuts(periods::spans),
    );
}

fn run(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let books = Books::of(tx)?;
    let (since, until) = period(tx, params)?;
    let side = params.text("side");
    let is_credit = side == account::PAYABLE;
    let own = books.posted().and(field("account_type").eq(side.as_str()));
    let before = own.clone().and(field("date").lt(since));
    let within = own
        .clone()
        .and(field("date").ge(since))
        .and(field("date").le(until));
    match params.value("partner").as_ref_id() {
        Some(partner) => {
            let top = tx.link(partner::MODEL, partner, "commercial_id")?;
            let title = tx.label(partner::MODEL, partner)?;
            let theirs = field("partner_id").eq(top);
            let ledger = Ledger {
                books,
                title,
                before: before.and(theirs.clone()),
                own: own.and(theirs),
                span: Span { since, until },
                is_credit,
                address: format!("report/account.partners?side={side}&partner={partner}"),
            };
            ledger.report(tx)
        }
        None => {
            let days = format!("since={since}&until={until}");
            let address = format!("report/account.partners?side={side}&{days}");
            summary(tx, books, before, within, is_credit, &address)
        }
    }
}

fn summary(
    tx: &mut Tx,
    books: Books,
    before: Domain,
    within: Domain,
    is_credit: bool,
    address: &str,
) -> Res<Report> {
    let mut report = Report::new(vec![
        ReportColumn::text("거래처"),
        ReportColumn::money("이월"),
        ReportColumn::money("차변"),
        ReportColumn::money("대변"),
        ReportColumn::money("잔액"),
    ]);
    let signed = |amount: Dec| if is_credit { amount.neg() } else { Ok(amount) };
    let mut rows: BTreeMap<Option<i64>, [Dec; 3]> = BTreeMap::new();
    for (partner, (debit, credit)) in sums(tx, before.clone(), "partner_id")? {
        rows.insert(partner, [debit.sub(credit)?, Dec::ZERO, Dec::ZERO]);
    }
    for (partner, (debit, credit)) in sums(tx, within.clone(), "partner_id")? {
        let row = rows.entry(partner).or_default();
        *row = [row.first().copied().unwrap_or(Dec::ZERO), debit, credit];
    }
    let mut named = Vec::new();
    for (partner, row) in rows {
        let label = match partner {
            Some(partner) => tx.label(partner::MODEL, partner)?,
            None => "거래처 없음".to_string(),
        };
        named.push((label, partner, row));
    }
    named.sort();
    let mut totals = [Dec::ZERO; 4];
    let mut others = [Dec::ZERO; 4];
    for (place, (label, partner, [brought, debit, credit])) in named.iter().enumerate() {
        let end = brought.add(*debit)?.sub(*credit)?;
        let amounts = [signed(*brought)?, *debit, *credit, signed(end)?];
        add(&mut totals, &amounts)?;
        if place < MOST {
            let row = ReportRow::new(books.row(label, &amounts));
            report.row(match partner {
                Some(partner) => row.leads_to(&format!("{address}&partner={partner}")),
                None => {
                    let own = before.clone().or(within.clone());
                    row.opens(lines(
                        own.and(field("partner_id").is_empty()),
                        "거래처 없음",
                    ))
                }
            });
        } else {
            add(&mut others, &amounts)?;
        }
    }
    others_row(&mut report, books, named.len(), &others);
    report.totals = books.row("합계", &totals);
    Ok(report)
}
