use super::periods::{Span, month_name};
use super::*;
use crate::entry::MODEL as MOVE;
use app_base::partner;

pub(super) fn screens(s: &mut Screens) {
    s.report(
        view("account.ledger", "계정별 원장", run)
            .param(
                Param::record("account", "계정과목", account::MODEL)
                    .required()
                    .default_with(first_cash),
            )
            .param(since_param())
            .param(until_param())
            .param(Param::record("partner", "거래처", partner::MODEL).placeholder("모든 거래처"))
            .shortcuts(periods::spans),
    );
}

fn first_cash(tx: &mut Tx) -> Res<Input> {
    let found = match tx.company() {
        Some(company) => account::of_types(tx, company, &[account::CASH])?,
        None => Vec::new(),
    };
    Ok(found
        .last()
        .map_or(Value::Null, |id| Value::Ref(*id))
        .into())
}

fn run(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let books = Books::of(tx)?;
    let account = params.link("account")?;
    let (since, until) = period(tx, params)?;
    let mut own = books.posted().and(field("account_id").eq(account));
    let mut address = format!("report/account.ledger?account={account}");
    if let Some(partner) = params.value("partner").as_ref_id() {
        let top = tx.link(partner::MODEL, partner, "commercial_id")?;
        own = own.and(field("partner_id").eq(top));
        address = format!("{address}&partner={partner}");
    }
    let group = tx.text(account::MODEL, account, "group")?;
    // A result starts every year from zero.
    let mut before = own.clone().and(field("date").lt(since));
    if matches!(group.as_str(), "income" | "expense") {
        let start = settings::fiscal_start(tx, books.company, since)?;
        before = before.and(field("date").ge(start));
    }
    let ledger = Ledger {
        books,
        title: tx.text(account::MODEL, account, "label")?,
        before,
        own,
        span: Span { since, until },
        is_credit: matches!(group.as_str(), "liability" | "equity" | "income"),
        address,
    };
    ledger.report(tx)
}

/// What was there before, and then what came and went.
pub(super) struct Ledger {
    pub books: Books,
    pub title: String,
    /// The lines that were brought forward.
    pub before: Domain,
    /// All lines, on any day.
    pub own: Domain,
    pub span: Span,
    /// Whether the balance grows with a credit.
    pub is_credit: bool,
    /// Of this report with all answers but the days.
    pub address: String,
}

/// The lines of a month or a day.
struct Part {
    span: Span,
    count: usize,
    debit: Dec,
    credit: Dec,
}

impl Ledger {
    pub fn report(&self, tx: &mut Tx) -> Res<Report> {
        let mut report = Report::new(vec![
            ReportColumn::date("일자"),
            ReportColumn::text("전표"),
            ReportColumn::text("거래처"),
            ReportColumn::text("내용").hide_narrow(),
            ReportColumn::money("차변"),
            ReportColumn::money("대변"),
            ReportColumn::money("잔액"),
        ]);
        let brought = tx.group(LINE, self.before.clone(), &[], &["balance"])?;
        let brought = brought
            .first()
            .and_then(|group| group.sums.first().copied())
            .unwrap_or(Dec::ZERO);
        let first = self.row("이월", None, brought)?;
        let title = format!("{} 이월", self.title);
        report.row(first.opens(lines(self.before.clone(), &title)));

        let months = self.parts(tx, 1)?;
        let count = months.iter().map(|part| part.count).sum();
        let (mut debits, mut credits) = (Dec::ZERO, Dec::ZERO);
        for part in &months {
            debits = debits.add(part.debit)?;
            credits = credits.add(part.credit)?;
        }
        if count <= MOST {
            self.each(tx, &mut report, brought, &months, count)?;
        } else if months.len() > 1 {
            self.condensed(&mut report, brought, &months)?;
            report.note =
                format!("줄이 {count}개여서 달마다 모았습니다. 달을 누르면 그 달의 줄이 나옵니다.");
        } else {
            let days = self.parts(tx, 0)?;
            if days.len() > 1 {
                self.condensed(&mut report, brought, &days)?;
                report.note = format!(
                    "줄이 {count}개여서 날마다 모았습니다. 날을 누르면 그날의 줄이 나옵니다."
                );
            } else {
                self.each(tx, &mut report, brought, &months, count)?;
                report.note = format!(
                    "줄이 {count}개여서 앞의 {MOST}개만 보입니다. 마지막 줄을 누르면 모두 나옵니다."
                );
            }
        }
        report.totals = vec![
            text("합계"),
            ReportCell::Blank,
            ReportCell::Blank,
            ReportCell::Blank,
            self.books.money(debits),
            self.books.money(credits),
            self.books
                .money(self.signed(brought.add(debits)?.sub(credits)?)?),
        ];
        Ok(report)
    }

    fn within(&self, span: Span) -> Domain {
        self.own.clone().and(span.condition())
    }

    fn signed(&self, balance: Dec) -> Res<Dec> {
        if self.is_credit {
            balance.neg()
        } else {
            Ok(balance)
        }
    }

    /// The sums of each month, or of each day if `months` is 0, that has lines.
    fn parts(&self, tx: &mut Tx, months: i32) -> Res<Vec<Part>> {
        let by = if months == 0 {
            "date:day"
        } else {
            "date:month"
        };
        let mut found = Vec::new();
        for group in tx.group(LINE, self.within(self.span), &[by], &["debit", "credit"])? {
            if let (Some(Value::Date(since)), [debit, credit]) =
                (group.keys.first(), group.sums.as_slice())
            {
                let until = if months == 0 {
                    *since
                } else {
                    since.month_end()
                };
                found.push(Part {
                    span: Span {
                        since: (*since).max(self.span.since),
                        until: until.min(self.span.until),
                    },
                    count: group.count,
                    debit: *debit,
                    credit: *credit,
                });
            }
        }
        Ok(found)
    }

    /// Something that is no line: a name, what it adds up to, and the balance after it.
    fn row(&self, name: &str, sums: Option<&Part>, balance: Dec) -> Res<ReportRow> {
        let money = |amount: Option<Dec>| {
            amount.map_or(ReportCell::Blank, |amount| self.books.money_if_any(amount))
        };
        Ok(ReportRow::new(vec![
            ReportCell::Blank,
            text(name),
            ReportCell::Blank,
            sums.map_or(ReportCell::Blank, |part| text(&format!("{}줄", part.count))),
            money(sums.map(|part| part.debit)),
            money(sums.map(|part| part.credit)),
            self.books.money(self.signed(balance)?),
        ]))
    }

    /// Line by line, with the sums of a month below it if there are several.
    fn each(
        &self,
        tx: &mut Tx,
        report: &mut Report,
        brought: Dec,
        months: &[Part],
        count: usize,
    ) -> Res<()> {
        let mut balance = brought;
        let mut shown = 0usize;
        for month in months {
            let query = Query::new(self.within(month.span)).order("date, move_id, id");
            for id in tx.page(LINE, &query.page(0, MOST))? {
                let debit = tx.dec(LINE, id, "debit")?;
                let credit = tx.dec(LINE, id, "credit")?;
                balance = balance.add(debit)?.sub(credit)?;
                shown = shown.saturating_add(1);
                let entry = tx.link(LINE, id, "move_id")?.unwrap_or(0);
                let date = tx.date(LINE, id, "date")?;
                let cells = vec![
                    date.map_or(ReportCell::Blank, ReportCell::Date),
                    ReportCell::Text(tx.text(LINE, id, "number")?),
                    ReportCell::Text(tx.link_label(LINE, id, "partner_id")?),
                    ReportCell::Text(tx.text(LINE, id, "what")?),
                    self.books.money_if_any(debit),
                    self.books.money_if_any(credit),
                    self.books.money(self.signed(balance)?),
                ];
                report.row(ReportRow::new(cells).opens(Outcome::open(MOVE, entry)));
            }
            if months.len() > 1 {
                let name = month_name(month.span.since);
                let title = format!("{} · {name}", self.title);
                let row = self.row(&format!("{name} 합계"), Some(month), balance)?;
                let opens = lines(self.within(month.span), &title);
                report.row(row.tone(Tone::Info).opens(opens));
            }
        }
        if count > shown {
            let left = count.saturating_sub(shown);
            let cells = vec![ReportCell::Blank, text(&format!("그 뒤의 {left}줄"))];
            let all = lines(self.within(self.span), &self.title);
            report.row(ReportRow::new(cells).tone(Tone::Info).opens(all));
        }
        Ok(())
    }

    /// One row for each month or day, which leads to this report about it.
    fn condensed(&self, report: &mut Report, brought: Dec, parts: &[Part]) -> Res<()> {
        let mut balance = brought;
        for part in parts {
            balance = balance.add(part.debit)?.sub(part.credit)?;
            let Span { since, until } = part.span;
            let name = if since == until {
                since.to_string()
            } else {
                month_name(since)
            };
            let row = self.row(&name, Some(part), balance)?;
            report.row(row.leads_to(&format!("{}&since={since}&until={until}", self.address)));
        }
        Ok(())
    }
}
