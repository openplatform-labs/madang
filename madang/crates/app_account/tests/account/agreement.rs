//! All reports are about the same lines, so what one of them says has to fit the others.

use crate::setup::{account, day, report};
use app_account::entry::{LINE, MODEL};
use mbase::{Date, Dec, Res};
use mkernel::*;
use mui::{Report, ReportCell, Views};

/// The amount in a cell, zero for an empty one.
pub fn amount(cell: &ReportCell) -> Dec {
    match cell {
        ReportCell::Money(amount, _) | ReportCell::Number(amount) => *amount,
        _ => Dec::ZERO,
    }
}

/// Accounts stand a little to the right.
pub fn label(cells: &[ReportCell]) -> String {
    match cells.first() {
        Some(ReportCell::Text(label)) => label.trim().to_string(),
        _ => String::new(),
    }
}

/// The amounts of the row with this label, or zeros.
pub fn row(report: &Report, name: &str) -> Vec<Dec> {
    let found = report.rows.iter().find(|row| label(&row.cells) == name);
    match found {
        Some(row) => row.cells.iter().map(amount).collect(),
        None => vec![Dec::ZERO; report.columns.len()],
    }
}

pub fn totals(report: &Report) -> Vec<Dec> {
    report.totals.iter().map(amount).collect()
}

fn balance(tx: &mut Tx, domain: Domain) -> Res<Dec> {
    let posted = field("state").eq("posted").and(domain);
    let lines = tx.search(LINE, posted)?;
    tx.sum(LINE, &lines, "balance")
}

/// Compares the reports as they were at the end of this day.
pub fn check(tx: &mut Tx, views: &Views, on: Date) -> Res<()> {
    let start = Date::from_ymd(on.year(), 1, 1)?;
    let period = || vals! { "since" => start, "until" => on };
    let trial = report(tx, views, "account.trial", vals! { "until" => on })?;
    let sums = totals(&trial);
    assert_eq!(sums[1], sums[4], "balances on {on}");
    assert_eq!(sums[2], sums[3], "sums on {on}");

    let mut result = Dec::ZERO;
    let mut sides = [Dec::ZERO; 2];
    for account in tx.page("account.account", &Query::new(Domain::All))? {
        let name = tx.text("account.account", account, "label")?;
        let group = tx.text("account.account", account, "group")?;
        let is_result = matches!(group.as_str(), "income" | "expense");
        let mut own = field("account_id").eq(account).and(field("date").le(on));
        if is_result {
            own = own.and(field("date").ge(start));
        }
        let wanted = balance(tx, own)?;
        let found = row(&trial, &name);
        assert_eq!(found[1].sub(found[4])?, wanted, "{name} on {on}");
        if is_result {
            result = result.sub(wanted)?;
        } else if group == "asset" {
            sides[0] = sides[0].add(wanted)?;
        } else {
            sides[1] = sides[1].sub(wanted)?;
        }
        if !wanted.is_zero() {
            let mut params = period();
            params.put("account", account);
            let ledger = report(tx, views, "account.ledger", params)?;
            let end = totals(&ledger)[6];
            let is_credit = matches!(group.as_str(), "liability" | "equity" | "income");
            let end = if is_credit { end.neg()? } else { end };
            assert_eq!(end, wanted, "the ledger of {name} on {on}");
        }
    }

    let income = report(tx, views, "account.income", period())?;
    assert_eq!(row(&income, "순이익")[1], result, "the result on {on}");
    let sheet = report(tx, views, "account.balance", vals! { "on" => on })?;
    assert!(sheet.note.ends_with("현재"), "{}", sheet.note);
    assert_eq!(row(&sheet, "자산 총계")[1], sides[0]);
    assert_eq!(row(&sheet, "부채와 자본 총계")[1], sides[0]);
    assert_eq!(row(&sheet, "이 해의 손익")[1], result);

    for kind in ["receivable", "payable"] {
        let ageing = report(tx, views, &format!("account.{kind}"), vals! { "on" => on })?;
        let mut params = period();
        params.put("side", kind);
        let partners = report(tx, views, "account.partners", params)?;
        let own = field("account_type").eq(kind).and(field("date").le(on));
        let mut wanted = balance(tx, own)?;
        if kind == "payable" {
            wanted = wanted.neg()?;
        }
        assert_eq!(totals(&ageing)[7], wanted, "{kind} on {on}");
        assert_eq!(totals(&partners)[4], wanted, "{kind} by partner on {on}");
        for line in &ageing.rows {
            let name = label(&line.cells);
            assert_eq!(
                amount(&line.cells[7]),
                row(&partners, &name)[4],
                "{name} on {on}"
            );
        }
    }

    let vat = report(tx, views, "account.vat", period())?;
    let mut owed = Dec::ZERO;
    for code in ["2050", "1160"] {
        let own = field("account_id")
            .eq(account(tx, code)?)
            .and(field("tax_id").is_set())
            .and(field("date").ge(start))
            .and(field("date").le(on));
        owed = owed.sub(balance(tx, own)?)?;
    }
    let words = match owed.is_negative() {
        true => "돌려받을 세액",
        false => "낼 세액",
    };
    assert_eq!(row(&vat, words)[4], owed.abs()?, "the tax on {on}");
    Ok(())
}

/// Every figure of the two statements that is not a sum of others is the sum of the lines that it opens.
pub fn check_figures(tx: &mut Tx, views: &Views, since: Date, until: Date) -> Res<usize> {
    let mut count = 0;
    let ways = [
        (
            "account.income",
            ["months", "quarters", "before", "year"].as_slice(),
        ),
        ("account.balance", ["month", "year", "none"].as_slice()),
    ];
    for (key, ways) in ways {
        for way in ways {
            let params =
                vals! { "since" => since, "until" => until, "on" => until, "compare" => *way };
            let report = report(tx, views, key, params)?;
            for row in &report.rows {
                // What the row itself opens is behind its first figure in one, and behind their sum in the other.
                let first = row.opens.iter().map(|outcome| (1, outcome));
                let first = first.filter(|_| key == "account.balance");
                let cells = row.cells_open.iter().map(|(place, it)| (*place, it));
                for (place, outcome) in first.chain(cells) {
                    let Outcome::OpenList { domain, .. } = outcome else {
                        panic!("{outcome:?}");
                    };
                    let lines = tx.search(LINE, domain.clone())?;
                    let sum = tx.sum(LINE, &lines, "balance")?;
                    let shown = amount(&row.cells[place]);
                    let name = label(&row.cells);
                    assert!(
                        shown == sum || shown == sum.neg()?,
                        "{key} by {way}, {since} to {until}: {name} in {place} is {shown:?}, not {sum:?}"
                    );
                    if !sum.is_zero() {
                        count = usize::saturating_add(count, 1);
                    }
                }
            }
        }
    }
    Ok(count)
}

#[test]
fn the_reports_of_the_demo_agree_on_every_day() -> Res<()> {
    let mut office = crate::setup::Office::with_demo()?;
    let views = &office.views;
    office.db.run(&Ctx::system(), |tx| {
        for on in [
            "2026-10-28",
            "2026-10-29",
            "2026-11-15",
            "2026-11-30",
            "2026-12-24",
        ] {
            check(tx, views, day(on))?;
        }
        Ok(())
    })
}

/// What a row opens adds up to what the row says.
#[test]
fn every_row_opens_what_is_behind_its_figure() -> Res<()> {
    let mut office = crate::setup::Office::with_demo()?;
    let views = &office.views;
    office.db.run(&Ctx::system(), |tx| {
        let on = day("2026-12-10");
        let params = vals! { "on" => on, "until" => on, "since" => day("2026-11-01"), "side" => "receivable" };
        for (key, place) in [
            ("account.balance", 1),
            ("account.income", 1),
            ("account.vat", 4),
        ] {
            let report = report(tx, views, key, params.clone())?;
            let mut count = 0;
            for row in &report.rows {
                let Some(Outcome::OpenList { model, domain, .. }) = &row.opens else {
                    continue;
                };
                assert_eq!(model, LINE);
                let lines = tx.search(LINE, domain.clone())?;
                let sum = tx.sum(LINE, &lines, "balance")?.abs()?;
                assert_eq!(sum, amount(&row.cells[place]).abs()?, "{key} {}", label(&row.cells));
                count += 1;
            }
            assert!(count > 2, "{key} opens nothing");
        }
        assert_eq!(tx.count(MODEL, field("state").eq("draft"))?, 3);
        Ok(())
    })
}
