//! The income statement with a column for each segment, and what its figures open.

use crate::setup::*;
use app_account::entry;
use app_segment::shift::shift;
use mui::{Report, ReportCell, ReportRow, Views};
use std::collections::BTreeMap;

pub const KEY: &str = "segment.income";

pub fn amount(cell: Option<&ReportCell>) -> Dec {
    match cell {
        Some(ReportCell::Money(amount, _)) => *amount,
        _ => Dec::ZERO,
    }
}

pub fn name(row: &ReportRow) -> String {
    match row.cells.first() {
        Some(ReportCell::Text(name)) => name.trim().to_string(),
        _ => String::new(),
    }
}

pub fn labels(report: &Report) -> Vec<&str> {
    report
        .columns
        .iter()
        .map(|own| own.label.as_str())
        .collect()
}

pub fn report(tx: &mut Tx, views: &Views, key: &str, params: Vals) -> Res<Report> {
    let company = tx.xid("base.company")?;
    tx.in_company(Some(company), |tx| (views.report(key)?.run)(tx, &params))
}

/// By the name of the row, one of the columns.
pub fn column(report: &Report, place: usize) -> BTreeMap<String, Dec> {
    let rows = report.rows.iter();
    rows.map(|row| (name(row), amount(row.cells.get(place))))
        .filter(|(_, amount)| !amount.is_zero())
        .collect()
}

pub fn figure(report: &Report, row: &str, label: &str) -> Dec {
    let place = labels(report).iter().position(|own| *own == label).unwrap();
    column(report, place).get(row).copied().unwrap_or(Dec::ZERO)
}

/// What the lines come to that a figure opens.
pub fn behind(tx: &mut Tx, row: &ReportRow, place: usize) -> Res<Dec> {
    let own = row.cells_open.iter().find(|(own, _)| *own == place);
    let Some(Outcome::OpenList { model, domain, .. }) =
        own.map(|(_, outcome)| outcome).or(row.opens.as_ref())
    else {
        panic!("{:?} opens nothing", row.cells);
    };
    assert_eq!(model, ITEM);
    let ids = tx.search(ITEM, domain.clone())?;
    tx.sum(ITEM, &ids, "balance")
}

/// What the stage has to hold: the last column is the income statement, the others add up to it, each figure is the sum
/// of the lines that it opens, and the result without a segment is what the list of missing lines says.
pub fn check(tx: &mut Tx, views: &Views, since: &str, until: &str) -> Res<Report> {
    let days = || vals! { "since" => day(since), "until" => day(until) };
    let own = report(tx, views, KEY, days().set("compare", "segments"))?;
    let company = report(tx, views, "account.income", days().set("compare", "before"))?;
    let last = own.columns.len().saturating_sub(1);
    assert_eq!(labels(&own)[last], "회사");
    assert_eq!(column(&own, last), column(&company, 1), "{since} {until}");
    let (missing, rows): (Vec<&ReportRow>, Vec<&ReportRow>) =
        own.rows.iter().partition(|row| row.cells.len() == 1);
    for row in rows {
        let cells: Vec<Dec> = row.cells.iter().map(|cell| amount(Some(cell))).collect();
        assert_eq!(Dec::sum(&cells[1..last])?, cells[last], "{}", name(row));
        if row.opens.is_some() {
            for (place, cell) in cells.iter().enumerate().skip(1) {
                let found = behind(tx, row, place)?;
                assert_eq!(found.abs()?, cell.abs()?, "{} {place}", name(row));
            }
        }
    }
    // Lines from before the start want none.
    if since >= "2026-12-01" {
        let place = labels(&own).iter().position(|own| *own == NOTHING);
        let result = own.rows.iter().find(|row| name(row) == "순이익").unwrap();
        let open = place.map_or(Dec::ZERO, |place| amount(result.cells.get(place)));
        let listed = match missing.as_slice() {
            [row] => behind(tx, row, 0)?,
            _ => Dec::ZERO,
        };
        assert_eq!(listed.neg()?, open);
    }
    Ok(own)
}

fn book(tx: &mut Tx, amount: i64, own: Option<i64>, date: &str) -> Res<i64> {
    let made = cost(tx, "6010", amount, own, date)?;
    entry::post(tx, &[made])?;
    Ok(counted(tx, made)?[0])
}

#[test]
fn the_last_column_is_the_income_statement_of_any_period() -> Res<()> {
    let (mut db, views) = db()?;
    step(&mut db, |tx| {
        let firm = firm(tx)?;
        // One before there were segments, one without any, and some of several months.
        book(tx, 100, None, "2026-11-20")?;
        book(tx, 200, None, "2026-12-05")?;
        for (amount, own, date) in [
            (1000, firm.machines, "2026-12-10"),
            (2000, firm.parts, "2026-12-31"),
            (4000, firm.common, "2027-01-01"),
            (8000, firm.parts, "2027-02-15"),
        ] {
            book(tx, amount, Some(own), date)?;
        }
        let work = vals! {
            "product_id" => firm.work, "quantity" => 1, "unit_price" => 9000, OF => firm.machines,
        };
        sell(tx, vals! { "partner_id" => firm.customer }, work)?;
        for since in [
            "2026-01-01",
            "2026-11-20",
            "2026-12-01",
            "2026-12-06",
            "2027-01-01",
        ] {
            for until in ["2026-12-05", "2026-12-31", "2027-01-31", "2027-12-31"] {
                if since <= until {
                    check(tx, &views, since, until)?;
                }
            }
        }
        let year = check(tx, &views, "2026-01-01", "2026-12-31")?;
        assert_eq!(
            labels(&year),
            ["과목", "부품사업부", "설비사업부", NOTHING, "회사"]
        );
        assert_eq!(figure(&year, "판매비와관리비", NOTHING), dec("300"));
        assert!(
            year.note.contains("2026년 12월 1일 앞의 줄"),
            "{}",
            year.note
        );
        assert_eq!(name(year.rows.last().unwrap()), "부문이 빠진 줄 1개");
        // Common stands after the others, whatever it is called.
        let all = check(tx, &views, "2026-12-01", "2027-12-31")?;
        assert_eq!(labels(&all)[3..], ["공통", NOTHING, "회사"]);
        assert!(!all.note.contains("앞의 줄"), "{}", all.note);
        Ok(())
    })
}

#[test]
fn one_segment_goes_by_months() -> Res<()> {
    let (mut db, views) = db()?;
    step(&mut db, |tx| {
        let firm = firm(tx)?;
        for (amount, own, date) in [
            (1000, firm.parts, "2026-12-10"),
            (2000, firm.parts, "2027-01-10"),
            (4000, firm.machines, "2027-01-10"),
        ] {
            book(tx, amount, Some(own), date)?;
        }
        let days = || vals! { "since" => day("2026-12-01"), "until" => day("2027-12-31") };
        let own = days().set("segment", firm.parts);
        let months = report(tx, &views, KEY, own.clone().set("compare", "segments"))?;
        assert_eq!(
            labels(&months),
            ["과목", "2026년 12월", "2027년 1월", "합계"]
        );
        assert_eq!(figure(&months, "판매비와관리비", "합계"), dec("3000"));
        assert!(months.note.contains("부품사업부"), "{}", months.note);
        for row in months.rows.iter().filter(|row| row.opens.is_some()) {
            for place in 1..4 {
                let found = behind(tx, row, place)?;
                assert_eq!(found.abs()?, amount(row.cells.get(place)).abs()?);
            }
        }
        // By months without one it is the income statement.
        let months = report(tx, &views, KEY, days().set("compare", "months"))?;
        let company = report(
            tx,
            &views,
            "account.income",
            days().set("compare", "months"),
        )?;
        assert_eq!(months, company);
        Ok(())
    })
}

#[test]
fn more_than_twelve_are_added_up_and_lead_below() -> Res<()> {
    let (mut db, views) = db()?;
    step(&mut db, |tx| {
        let firm = firm(tx)?;
        let company = tx.xid("base.company")?;
        let mut below = Vec::new();
        for top in ["가", "나"] {
            let above = segment(tx, top)?;
            for place in 0..6i64 {
                let vals = vals! {
                    "name" => format!("{top}{place}"), "company_id" => company, "parent_id" => above,
                };
                below.push(tx.create(SEGMENT, vals)?);
            }
        }
        for (place, own) in below.iter().enumerate() {
            book(tx, (place as i64).saturating_add(1), Some(*own), TODAY)?;
        }
        let twelve = check(tx, &views, "2026-12-01", "2026-12-31")?;
        assert_eq!(twelve.columns.len(), 14);
        assert!(twelve.rows.iter().all(|row| row.cells_lead.is_empty()));
        book(tx, 50, Some(firm.common), TODAY)?;
        book(tx, 60, None, TODAY)?;
        let short = check(tx, &views, "2026-12-01", "2026-12-31")?;
        assert_eq!(
            labels(&short),
            ["과목", "가", "나", "공통", NOTHING, "회사"]
        );
        assert_eq!(figure(&short, "판매비와관리비", "가"), dec("21"));
        assert!(short.note.contains("지금의 부문 구조"), "{}", short.note);
        let costs = short
            .rows
            .iter()
            .find(|row| name(row) == "판매비와관리비")
            .unwrap();
        let places: Vec<usize> = costs.cells_lead.iter().map(|(place, _)| *place).collect();
        assert_eq!(places, [1, 2], "what has nothing below opens its lines");
        let above = tx.link(SEGMENT, below[0], "parent_id")?.unwrap();
        assert_eq!(
            costs.cells_lead[0].1,
            format!("report/segment.income?segment={above}&since=2026-12-01&until=2026-12-31")
        );
        let params = vals! {
            "since" => day("2026-12-01"), "until" => day("2026-12-31"), "segment" => above,
            "compare" => "segments",
        };
        let inside = report(tx, &views, KEY, params)?;
        assert_eq!(
            labels(&inside),
            ["과목", "가0", "가1", "가2", "가3", "가4", "가5", "가"]
        );
        assert_eq!(figure(&inside, "판매비와관리비", "가"), dec("21"));
        let costs = inside
            .rows
            .iter()
            .find(|row| name(row) == "판매비와관리비")
            .unwrap();
        assert_eq!(behind(tx, costs, 7)?, dec("21"));
        // Too many side by side: the small ones stand together, and the sums still hold.
        for place in 0..14i64 {
            let own = segment(tx, &format!("나란히 {place:02}"))?;
            book(tx, place.saturating_add(100), Some(own), TODAY)?;
        }
        let many = check(tx, &views, "2026-12-01", "2026-12-31")?;
        assert_eq!(many.columns.len(), 15, "{:?}", labels(&many));
        assert!(
            labels(&many).contains(&"그 밖의 부문 6곳"),
            "{:?}",
            labels(&many)
        );
        Ok(())
    })
}

#[test]
fn a_line_is_missing_until_it_was_moved() -> Res<()> {
    let (mut db, views) = db()?;
    step(&mut db, |tx| {
        let firm = firm(tx)?;
        let item = book(tx, 700, None, TODAY)?;
        let list = |tx: &mut Tx, views: &Views| -> Res<Vec<i64>> {
            let found = check(tx, views, "2026-12-01", "2026-12-31")?;
            let last = found.rows.last().unwrap();
            match &last.opens {
                Some(Outcome::OpenList { domain, .. }) => tx.search(ITEM, domain.clone()),
                _ => Ok(Vec::new()),
            }
        };
        assert_eq!(list(tx, &views)?, [item]);
        let made = shift(tx, &[item], firm.parts, day(TODAY), "빠진 부문")?;
        assert!(list(tx, &views)?.is_empty());
        // The move is taken back, so the line wants a segment again, and only once.
        tx.run_action(MOVE, "reverse", &made, &vals! { "date" => day(TODAY) })?;
        assert_eq!(list(tx, &views)?, [item]);
        // The line that has put the amount back isn't one to move.
        let back = field("mirror_of_id.move_id")
            .is_in(made)
            .and(field(OF).is_empty());
        let back = tx.find(ITEM, back)?.unwrap();
        let moved = shift(tx, &[back], firm.machines, day(TODAY), "또");
        assert!(refusal(moved).contains("처음에 옮겼던 줄"));
        shift(tx, &[item], firm.machines, day(TODAY), "다시")?;
        assert!(list(tx, &views)?.is_empty());
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_company_without_segments_is_told_so() -> Res<()> {
    let (mut db, views) = db()?;
    let params = || {
        vals! {
            "since" => day("2026-12-01"), "until" => day("2026-12-31"), "compare" => "segments",
        }
    };
    let found = step(&mut db, |tx| report(tx, &views, KEY, params()));
    assert!(refusal(found).contains("부문이 없습니다"));
    step(&mut db, |tx| {
        segment(tx, "하나")?;
        book(tx, 700, None, TODAY)?;
        let found = check(tx, &views, "2026-11-30", "2026-12-31")?;
        assert!(found.note.contains("시작일"), "{}", found.note);
        Ok(())
    })
}
