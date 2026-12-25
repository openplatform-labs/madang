use super::*;

pub(super) fn screens(s: &mut Screens) {
    s.report(
        view("account.trial", "합계잔액시산표", run)
            .note("회계연도의 첫날부터 기준일까지입니다. 자산, 부채, 자본의 합계에는 앞 해에서 넘어온 잔액이 들어 있습니다.")
            .param(
                Param::date("until", "기준일")
                    .required()
                    .default_with(this_day),
            )
            .shortcuts(periods::days_until),
    );
}

fn run(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let books = Books::of(tx)?;
    let until = date_of(params, "until").unwrap_or(tx.today());
    let start = settings::fiscal_start(tx, books.company, until)?;
    let before = books.posted().and(field("date").lt(start));
    let within = books
        .posted()
        .and(field("date").ge(start))
        .and(field("date").le(until));
    let brought = balances(tx, before.clone())?;
    let moved = sums(tx, within, "account_id")?;

    let mut report = Report::new(vec![
        ReportColumn::text("계정과목"),
        ReportColumn::money("차변 잔액"),
        ReportColumn::money("차변 합계"),
        ReportColumn::money("대변 합계"),
        ReportColumn::money("대변 잔액"),
    ]);
    let mut totals = [Dec::ZERO; 4];
    let mut earlier = Dec::ZERO;
    let mut rows = Vec::new();
    for account in accounts(tx)? {
        let start_balance = brought.get(&account.id).copied().unwrap_or(Dec::ZERO);
        let (mut debit, mut credit) = moved.get(&Some(account.id)).copied().unwrap_or_default();
        if account.is_result() {
            earlier = earlier.add(start_balance)?;
        } else if start_balance.is_negative() {
            credit = credit.sub(start_balance)?;
        } else {
            debit = debit.add(start_balance)?;
        }
        if debit.is_zero() && credit.is_zero() {
            continue;
        }
        let ledger = format!(
            "report/account.ledger?account={}&since={start}&until={until}",
            account.id
        );
        rows.push((account.label.clone(), debit, credit, ledger));
    }
    if !earlier.is_zero() {
        let (debit, credit) = crate::entry::sides(earlier)?;
        rows.push(("앞 해까지의 손익".to_string(), debit, credit, String::new()));
    }
    for (label, debit, credit, ledger) in rows {
        let (more_debit, more_credit) = crate::entry::sides(debit.sub(credit)?)?;
        let amounts = [more_debit, debit, credit, more_credit];
        let mut cells = vec![text(&label)];
        for (amount, total) in amounts.iter().zip(totals.iter_mut()) {
            cells.push(books.money_if_any(*amount));
            *total = total.add(*amount)?;
        }
        // The ledger of the account goes on from here, month by month.
        let row = ReportRow::new(cells);
        report.row(if ledger.is_empty() {
            row.opens(lines(before.clone().and(is_result()), &label))
        } else {
            row.leads_to(&ledger)
        });
    }
    report.totals = vec![text("합계")];
    for total in totals {
        report.totals.push(books.money(total));
    }
    report.note = format!("{} ~ {}", start.korean(), until.korean());
    Ok(report)
}
