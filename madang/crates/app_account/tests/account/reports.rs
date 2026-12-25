//! Comparing periods, and going from a figure to what is behind it.

use crate::agreement::{amount, label, row, totals};
use crate::setup::{Office, account, day, partner, report};
use app_account::entry::{self, LINE};
use mbase::{Dec, Res};
use mkernel::*;
use mui::{Report, ReportRow, Shortcuts, Views};

fn labels(report: &Report) -> Vec<String> {
    let columns = report.columns.iter();
    columns.map(|column| column.label.clone()).collect()
}

/// Moves this amount from one account to the other.
fn moved(tx: &mut Tx, date: &str, debit: i64, credit: i64, value: Dec) -> Res<i64> {
    let lines = vec![
        vals! { "account_id" => debit, "debit" => value },
        vals! { "account_id" => credit, "credit" => value },
    ];
    entry::create_posted(tx, vals! { "date" => day(date) }, lines)
}

/// Debit less credit of the lines that a press on this cell shows.
fn behind(tx: &mut Tx, row: &ReportRow, column: usize) -> Res<Dec> {
    let own = row.cells_open.iter().find(|(place, _)| *place == column);
    let outcome = own.map(|(_, outcome)| outcome).or(row.opens.as_ref());
    let Some(Outcome::OpenList { model, domain, .. }) = outcome else {
        panic!("{:?} opens nothing", row.cells);
    };
    assert_eq!(model, LINE);
    let ids = tx.search(LINE, domain.clone())?;
    tx.sum(LINE, &ids, "balance")
}

/// The report that an address leads to.
fn follow(tx: &mut Tx, views: &Views, address: &str) -> Res<Report> {
    let (key, answers) = address.split_once('?').unwrap();
    let mut params = Vals::new();
    for (name, answer) in answers.split('&').filter_map(|pair| pair.split_once('=')) {
        match name {
            "account" | "partner" => {
                params.put(name, Value::Ref(answer.parse::<i64>().unwrap_or(0)))
            }
            "since" | "until" => params.put(name, day(answer)),
            _ => params.put(name, answer),
        }
    }
    report(tx, views, key.strip_prefix("report/").unwrap(), params)
}

#[test]
fn an_income_statement_has_a_column_for_each_month() -> Res<()> {
    let mut office = Office::with_demo()?;
    let views = &office.views;
    office.db.run(&Ctx::system(), |tx| {
        let year = |way: &str| vals! { "since" => day("2026-01-01"), "until" => day("2026-12-31"), "compare" => way };
        let months = report(tx, views, "account.income", year("months"))?;
        // Nothing happened before the first entry of October.
        assert_eq!(
            labels(&months),
            ["과목", "2026년 10월", "2026년 11월", "2026년 12월", "합계"]
        );
        let whole = report(tx, views, "account.income", year("before"))?;
        assert_eq!(labels(&whole), ["과목", "2026년", "2025년", "늘고 줄음"]);
        for found in &months.rows {
            let amounts: Vec<Dec> = found.cells[1..].iter().map(amount).collect();
            assert_eq!(Dec::sum(&amounts[..3])?, amounts[3], "{:?}", found.cells);
            let name = label(&found.cells);
            assert_eq!(row(&whole, &name)[1], amounts[3], "{name}");
            if found.opens.is_some() {
                for (place, amount) in amounts.iter().enumerate() {
                    let lines = behind(tx, found, place + 1)?;
                    assert_eq!(lines.abs()?, amount.abs()?, "{name} {place}");
                }
            }
        }
        let quarter = report(tx, views, "account.income", year("quarters"))?;
        assert_eq!(labels(&quarter), ["과목", "2026년 4분기"]);
        assert_eq!(row(&quarter, "순이익")[1], row(&whole, "순이익")[1]);
        Ok(())
    })
}

#[test]
fn one_month_alone_stands_beside_the_month_before() -> Res<()> {
    let mut office = Office::with_demo()?;
    let views = &office.views;
    office.db.run(&Ctx::system(), |tx| {
        let month = |since: &str, until: &str, way: &str| vals! { "since" => day(since), "until" => day(until), "compare" => way };
        let december = month("2026-12-01", "2026-12-31", "months");
        let december = report(tx, views, "account.income", december)?;
        assert_eq!(
            labels(&december),
            ["과목", "2026년 12월", "2026년 11월", "늘고 줄음"]
        );
        let november = month("2026-11-01", "2026-11-30", "before");
        let november = report(tx, views, "account.income", november)?;
        let result = row(&december, "순이익");
        assert_eq!(result[2], row(&november, "순이익")[1]);
        assert_eq!(result[3], result[1].sub(result[2])?);
        let year = month("2026-12-01", "2026-12-31", "year");
        let year = report(tx, views, "account.income", year)?;
        assert_eq!(labels(&year)[2], "2025년 12월");
        // Days that are no month are named below the title.
        let days = month("2026-12-05", "2026-12-14", "before");
        let days = report(tx, views, "account.income", days)?;
        assert_eq!(labels(&days)[1..3], ["이 기간", "비교 기간"]);
        assert!(days.note.contains("2026년 11월 25일 ~ 2026년 12월 4일"), "{}", days.note);
        Ok(())
    })
}

#[test]
fn a_balance_sheet_stands_beside_an_earlier_one() -> Res<()> {
    let mut office = Office::with_demo()?;
    let views = &office.views;
    office.db.run(&Ctx::system(), |tx| {
        let sheet = |on: &str, way: &str| vals! { "on" => day(on), "compare" => way };
        let now = report(tx, views, "account.balance", sheet("2026-12-24", "month"))?;
        assert_eq!(
            labels(&now),
            ["과목", "2026년 12월 24일", "2026년 11월 30일", "늘고 줄음"]
        );
        let before = report(tx, views, "account.balance", sheet("2026-11-30", "none"))?;
        for found in &before.rows {
            let name = label(&found.cells);
            assert_eq!(row(&now, &name)[2], amount(&found.cells[1]), "{name}");
        }
        for found in now.rows.iter().filter(|row| row.opens.is_some()) {
            for column in [1, 2] {
                let lines = behind(tx, found, column)?;
                assert_eq!(lines.abs()?, amount(&found.cells[column]).abs()?);
            }
        }
        // The company has no books of the year before.
        let year = report(tx, views, "account.balance", sheet("2026-12-24", "year"))?;
        assert_eq!(labels(&year), ["과목", "금액"]);
        Ok(())
    })
}

#[test]
fn a_ledger_adds_up_its_months() -> Res<()> {
    let mut office = Office::new()?;
    let views = &office.views;
    office.db.run(&Ctx::system(), |tx| {
        let (cash, bank) = (account(tx, "1010")?, account(tx, "1020")?);
        for (date, value) in [("2026-09-30", 7), ("2026-10-05", 100), ("2026-10-20", 20), ("2026-12-01", 3)] {
            moved(tx, date, cash, bank, Dec::from(value))?;
        }
        let params = |since: &str| vals! { "account" => cash, "since" => day(since), "until" => day("2026-12-31") };
        let ledger = report(tx, views, "account.ledger", params("2026-10-01"))?;
        let names: Vec<String> = ledger.rows.iter().map(|row| label(&row.cells[1..])).collect();
        assert_eq!(names[0], "이월");
        assert_eq!(names[3], "2026년 10월 합계");
        assert_eq!(names[5], "2026년 12월 합계");
        let sums = |place: usize| -> Vec<Dec> { ledger.rows[place].cells[4..].iter().map(amount).collect() };
        assert_eq!(sums(3), [120, 0, 127].map(Dec::from));
        assert_eq!(sums(5), [3, 0, 130].map(Dec::from));
        assert_eq!(behind(tx, &ledger.rows[3], 4)?, Dec::from(120));
        assert_eq!(totals(&ledger)[4..], [123, 0, 130].map(Dec::from));
        // The sums of one month are those of the report.
        let december = report(tx, views, "account.ledger", params("2026-12-01"))?;
        assert_eq!(december.rows.len(), 2);
        Ok(())
    })
}

#[test]
fn a_long_ledger_goes_from_months_to_days_to_lines() -> Res<()> {
    let mut office = Office::new()?;
    let views = &office.views;
    office.db.run(&Ctx::system(), |tx| {
        let (cash, bank) = (account(tx, "1010")?, account(tx, "1020")?);
        for (date, count) in [
            ("2026-10-05", 600),
            ("2026-11-02", 600),
            ("2026-11-03", 1000),
        ] {
            let mut lines = vec![vals! { "account_id" => bank, "credit" => count }];
            lines.extend((0..count).map(|_| vals! { "account_id" => cash, "debit" => 1 }));
            entry::create_posted(tx, vals! { "date" => day(date) }, lines)?;
        }
        let mut address =
            format!("report/account.ledger?account={cash}&since=2026-01-01&until=2026-12-31");
        let mut seen = Vec::new();
        loop {
            let ledger = follow(tx, views, &address)?;
            assert!(ledger.rows.len() < 1000);
            seen.push((ledger.rows.len(), totals(&ledger)[4], ledger.note.clone()));
            match ledger.rows.last().unwrap() {
                last if last.leads_to.is_empty() => {
                    assert_eq!(label(&last.cells[1..]), "그 뒤의 10줄");
                    assert_eq!(behind(tx, last, 1)?, Dec::from(1000));
                    break;
                }
                last => address = last.leads_to.clone(),
            }
        }
        let sums: Vec<_> = seen.iter().map(|(rows, sum, _)| (*rows, *sum)).collect();
        let wanted = [(3, 2200), (3, 1600), (992, 1000)];
        assert_eq!(sums, wanted.map(|(rows, sum)| (rows, Dec::from(sum))));
        assert!(seen[0].2.contains("달을 누르면") && seen[1].2.contains("날을 누르면"));
        Ok(())
    })
}

#[test]
fn partners_without_room_are_added_up_in_the_last_row() -> Res<()> {
    let mut office = Office::new()?;
    let views = &office.views;
    office.db.run(&Ctx::system(), |tx| {
        let open = tx.find("account.account", field("type").eq("receivable"))?.unwrap();
        let sales = account(tx, "4010")?;
        let mut lines = vec![vals! { "account_id" => sales, "credit" => 1_000 }];
        for number in 0..1_000 {
            let partner = partner(tx, &format!("거래처 {number:04}"))?;
            lines.push(vals! { "account_id" => open, "debit" => 1, "partner_id" => partner });
        }
        entry::create_posted(tx, vals! { "date" => day("2026-12-01") }, lines)?;
        let params = vals! { "side" => "receivable", "since" => day("2026-12-01"), "until" => day("2026-12-31") };
        let ledger = report(tx, views, "account.partners", params)?;
        let ageing = report(tx, views, "account.receivable", vals! { "on" => day("2026-12-24") })?;
        for (report, last) in [(ledger, 4), (ageing, 7)] {
            assert_eq!(report.rows.len(), 991);
            let rest = report.rows.last().unwrap();
            assert_eq!(label(&rest.cells), "그 밖의 거래처 10곳");
            assert_eq!(amount(&rest.cells[last]), Dec::from(10));
            assert_eq!(totals(&report)[last], Dec::from(1_000));
        }
        Ok(())
    })
}

#[test]
fn the_periods_of_a_report_are_whole_ones() -> Res<()> {
    let mut office = Office::new()?;
    let views = &office.views;
    office.db.run(&Ctx::system(), |tx| {
        let mut offered = |key: &str, vals: Vals| -> Res<Shortcuts> {
            (views.report(key)?.shortcuts.unwrap())(tx, &vals)
        };
        let answers = |shortcuts: &Shortcuts| -> Vec<String> {
            let choices = shortcuts.choices.iter();
            choices
                .map(|it| {
                    let days: Vec<&str> = it.answers.iter().map(|(_, day)| day.as_str()).collect();
                    format!("{} {}", it.label, days.join(" "))
                })
                .collect()
        };
        let days =
            |since: &str, until: &str| vals! { "since" => day(since), "until" => day(until) };
        let found = offered("account.income", days("2026-12-01", "2026-12-31"))?;
        assert_eq!(
            answers(&found),
            [
                "이번 달 2026-12-01 2026-12-31",
                "지난달 2026-11-01 2026-11-30",
                "이번 분기 2026-10-01 2026-12-31",
                "지난 분기 2026-07-01 2026-09-30",
                "올해 2026-01-01 2026-12-31",
                "지난해 2025-01-01 2025-12-31",
            ]
        );
        assert_eq!(found.before.unwrap().label, "2026년 11월");
        assert_eq!(
            found.after, None,
            "nobody reads books that are still to come"
        );
        let found = offered("account.ledger", days("2026-10-05", "2026-10-14"))?;
        assert_eq!(found.before.unwrap().label, "2026-09-25 ~ 2026-10-04");
        assert_eq!(found.after.unwrap().label, "2026-10-15 ~ 2026-10-24");
        // No step leads out of the calendar.
        let found = offered("account.vat", days("0001-01-01", "0001-01-31"))?;
        assert_eq!(found.before, None);
        assert_eq!(found.after.unwrap().label, "1년 2월");

        let found = offered("account.balance", vals! { "on" => day("2026-11-30") })?;
        assert_eq!(
            answers(&found),
            [
                "오늘 2026-12-24",
                "지난달 말 2026-11-30",
                "지난 분기 말 2026-09-30",
                "지난해 말 2025-12-31",
            ]
        );
        assert_eq!(found.before.unwrap().label, "2026년 10월 31일");
        // The month isn't over yet.
        assert_eq!(found.after.unwrap().label, "2026년 12월 24일");
        Ok(())
    })
}

#[test]
fn a_sum_leads_to_the_ledger_that_ends_with_it() -> Res<()> {
    let mut office = Office::with_demo()?;
    let views = &office.views;
    office.db.run(&Ctx::system(), |tx| {
        let (since, until) = (day("2026-11-01"), day("2026-12-10"));
        let trial = report(tx, views, "account.trial", vals! { "until" => until })?;
        let sides = ["receivable", "payable"].map(|side| {
            let params = vals! { "side" => side, "since" => since, "until" => until };
            report(tx, views, "account.partners", params)
        });
        let [customers, suppliers] = sides;
        let mut count = 0;
        for (report, is_trial) in [(trial, true), (customers?, false), (suppliers?, false)] {
            for row in report.rows.iter().filter(|row| !row.leads_to.is_empty()) {
                let ledger = follow(tx, views, &row.leads_to)?;
                let end = totals(&ledger)[6];
                let wanted = amount(&row.cells[4]);
                if is_trial {
                    assert_eq!(
                        end.abs()?,
                        amount(&row.cells[1]).max(wanted),
                        "{:?}",
                        row.cells
                    );
                } else {
                    assert_eq!(end, wanted, "{:?}", row.cells);
                }
                count += 1;
            }
        }
        assert!(count > 30, "{count}");
        Ok(())
    })
}
