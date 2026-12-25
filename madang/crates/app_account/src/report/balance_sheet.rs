use super::*;

const WAYS: [(&str, &str); 3] = [
    ("month", "지난달 말과"),
    ("year", "지난해 말과"),
    ("none", "하지 않음"),
];

pub(super) fn screens(s: &mut Screens) {
    s.report(
        view("account.balance", "재무상태표", run)
            .param(
                Param::date("on", "기준일")
                    .required()
                    .default_with(this_day),
            )
            .param(
                Param::choice("compare", "비교", &WAYS)
                    .required()
                    .default("month"),
            )
            .shortcuts(periods::days_on),
    );
}

const GROUPS: [(&str, &str); 3] = [("asset", "자산"), ("liability", "부채"), ("equity", "자본")];

/// The books at the end of a day.
struct Moment {
    on: Date,
    /// The first day of its fiscal year.
    start: Date,
    balances: BTreeMap<i64, Dec>,
    /// The part of the years before.
    earlier: BTreeMap<i64, Dec>,
}

impl Moment {
    /// The months end with this day, or this day ends one of them.
    fn of(tx: &mut Tx, books: Books, months: &Months, on: Date) -> Res<Moment> {
        let start = settings::fiscal_start(tx, books.company, on)?;
        Ok(Moment {
            on,
            start,
            balances: months.sum(|month| month <= on)?,
            earlier: months.sum(|month| month < start)?,
        })
    }

    fn until(&self, books: Books) -> Domain {
        books.posted().and(field("date").le(self.on))
    }

    /// Income less expenses of the years before, and of this one.
    fn results(&self, accounts: &[Account]) -> Res<[Dec; 2]> {
        let [mut earlier, mut all] = [Dec::ZERO; 2];
        for account in accounts.iter().filter(|account| account.is_result()) {
            let of = |sums: &BTreeMap<i64, Dec>| sums.get(&account.id).copied();
            earlier = earlier.sub(of(&self.earlier).unwrap_or(Dec::ZERO))?;
            all = all.sub(of(&self.balances).unwrap_or(Dec::ZERO))?;
        }
        Ok([earlier, all.sub(earlier)?])
    }
}

fn run(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let books = Books::of(tx)?;
    let on = date_of(params, "on").unwrap_or(tx.today());
    let months = Months::of(tx, books.posted().and(field("date").le(on)))?;
    let mut moments = vec![Moment::of(tx, books, &months, on)?];
    let other = match params.text("compare").as_str() {
        "month" => Some(on.month_start().add_days(-1)?),
        "year" => Some(settings::fiscal_start(tx, books.company, on)?.add_days(-1)?),
        _ => None,
    };
    if let Some(other) = other {
        let other = Moment::of(tx, books, &months, other)?;
        // Before the first entry there is nothing to compare with.
        if !other.balances.is_empty() {
            moments.push(other);
        }
    }
    let mut columns = vec![ReportColumn::text("과목")];
    match moments.as_slice() {
        [now, before] => {
            columns.push(ReportColumn::money(&now.on.korean()));
            columns.push(ReportColumn::money(&before.on.korean()));
            columns.push(ReportColumn::money("늘고 줄음"));
        }
        _ => columns.push(ReportColumn::money("금액")),
    }
    let mut report = Report::new(columns);
    let sheet = Sheet {
        books,
        accounts: accounts(tx)?,
        moments,
    };
    let mut owned = sheet.nothing();
    let mut funded = sheet.nothing();
    for (group, title) in GROUPS {
        let (sum, rows) = sheet.group(group)?;
        for row in rows {
            report.row(row);
        }
        report.row(row(books, &format!("{title} 총계"), &sum, false)?.tone(Tone::Good));
        let side = if group == "asset" {
            &mut owned
        } else {
            &mut funded
        };
        add(side, &sum)?;
    }
    report.row(row(books, "부채와 자본 총계", &funded, false)?.tone(Tone::Good));
    report.note = if owned == funded {
        format!("{} 현재", on.korean())
    } else {
        "자산과 부채·자본의 합이 다릅니다. 개발자에게 알려 주십시오.".to_string()
    };
    Ok(report)
}

struct Sheet {
    books: Books,
    accounts: Vec<Account>,
    /// The day of the report, and the one to compare it with.
    moments: Vec<Moment>,
}

/// The sums of some rows for each moment, and the rows.
type Part = (Vec<Dec>, Vec<ReportRow>);

impl Sheet {
    fn nothing(&self) -> Vec<Dec> {
        vec![Dec::ZERO; self.moments.len()]
    }

    /// The types of accounts of a group, each with its accounts below it.
    fn group(&self, group: &str) -> Res<Part> {
        let mut sum = self.nothing();
        let mut rows = Vec::new();
        for (kind, title, _) in account::TYPES.iter().filter(|(_, _, own)| *own == group) {
            let (mut part, mut below) = self.of_accounts(kind)?;
            if *kind == "retained" {
                let (results, more) = self.results()?;
                add(&mut part, &results)?;
                below.extend(more);
            }
            if below.is_empty() {
                continue;
            }
            add(&mut sum, &part)?;
            rows.push(row(self.books, title, &part, false)?.tone(Tone::Info));
            rows.extend(below);
        }
        Ok((sum, rows))
    }

    fn of_accounts(&self, kind: &str) -> Res<Part> {
        let mut sum = self.nothing();
        let mut rows = Vec::new();
        for account in self.accounts.iter().filter(|account| account.kind == kind) {
            let mut amounts = Vec::new();
            let mut opens = Vec::new();
            for moment in &self.moments {
                let balance = moment.balances.get(&account.id).copied();
                let balance = balance.unwrap_or(Dec::ZERO);
                amounts.push(if account.is_credit() {
                    balance.neg()?
                } else {
                    balance
                });
                let own = moment.until(self.books);
                let own = own.and(field("account_id").eq(account.id));
                opens.push(lines(own, &account.label));
            }
            self.add_row(&account.label, &amounts, opens, &mut sum, &mut rows)?;
        }
        Ok((sum, rows))
    }

    /// What no entry has carried over to the equity yet.
    fn results(&self) -> Res<Part> {
        let mut sum = self.nothing();
        let mut rows = Vec::new();
        for (which, title) in ["앞 해까지의 손익", "이 해의 손익"].iter().enumerate() {
            let mut amounts = Vec::new();
            let mut opens = Vec::new();
            for moment in &self.moments {
                let of_year = if which == 0 {
                    field("date").lt(moment.start)
                } else {
                    field("date").ge(moment.start)
                };
                let own = moment.until(self.books).and(is_result()).and(of_year);
                let results = moment.results(&self.accounts)?;
                amounts.push(results.get(which).copied().unwrap_or(Dec::ZERO));
                opens.push(lines(own, title));
            }
            self.add_row(title, &amounts, opens, &mut sum, &mut rows)?;
        }
        Ok((sum, rows))
    }

    /// A row that is zero at each moment is left out.
    fn add_row(
        &self,
        label: &str,
        amounts: &[Dec],
        opens: Vec<Outcome>,
        sum: &mut [Dec],
        rows: &mut Vec<ReportRow>,
    ) -> Res<()> {
        if amounts.iter().all(|amount| amount.is_zero()) {
            return Ok(());
        }
        add(sum, amounts)?;
        let mut row = row(self.books, &format!("{INDENT}{label}"), amounts, true)?;
        for (place, outcome) in opens.into_iter().enumerate() {
            row = opening(row, place, outcome);
        }
        rows.push(row);
        Ok(())
    }
}

fn row(books: Books, label: &str, amounts: &[Dec], is_account: bool) -> Res<ReportRow> {
    let mut cells = vec![text(label)];
    for amount in amounts {
        cells.push(if is_account {
            books.money_if_any(*amount)
        } else {
            books.money(*amount)
        });
    }
    if let [now, before] = amounts {
        cells.push(books.money_if_any(now.sub(*before)?));
    }
    Ok(ReportRow::new(cells))
}

/// The row opens what the first figure says.
fn opening(row: ReportRow, place: usize, lines: Outcome) -> ReportRow {
    if place == 0 {
        row.opens(lines)
    } else {
        row.cell_opens(place.saturating_add(1), lines)
    }
}
