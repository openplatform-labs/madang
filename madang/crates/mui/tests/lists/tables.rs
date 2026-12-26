//! Rows, pages, sorting and totals.

use crate::demo::*;
use mbase::{Dec, Json, Res};
use mkernel::*;
use mui::{Column, Module, Screens};

#[test]
fn a_table_shows_what_people_read() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job")?;
    // As the model says: without a date first, and then the newest.
    assert_eq!(column(&browser, "name"), ["J5", "J1", "J2", "J3", "J4"]);
    let partners = ["", "김가네", "박가네", "김가네", "비밀상사"];
    assert_eq!(column(&browser, "partner_id"), partners);
    let states = ["접수", "접수", "수리 중", "접수", "완료"];
    assert_eq!(column(&browser, "state"), states);
    let days = ["", "오늘", "4일 지남", "80일 지남", "80일 지남"];
    assert_eq!(column(&browser, "date"), days);
    let totals = ["₩0", "₩100", "₩200", "$5.50", "₩400"];
    assert_eq!(column(&browser, "total"), totals);
    assert_eq!(browser.location(), "list/demo.job");
    assert_eq!(browser.data("shell", "/active"), Json::from("demo.job"));
    assert_eq!(number(&browser, "/count"), 5);
    assert_eq!(text_at(&browser, "/totals/total"), "₩700 · $5.50");
    assert_eq!(text_at(&browser, "/totals/hours"), "7.5");
    browser.save(env!("CARGO_TARGET_TMPDIR"), "list_table")
}

/// Two jobs cost nothing yet.
const QUIET: Module = Module {
    models: |_| Ok(()),
    screens: |s: &mut Screens| {
        s.change_list("demo.job", |list| {
            list.without_column("total")
                .without_column("weight")
                .column(Column::new("total").sum().hide_zero())
                .column(Column::new("weight").hide_zero())
        });
    },
    admin: mui::no_screens,
};

#[test]
fn a_zero_that_says_nothing_is_blank() -> Res<()> {
    let demo = Demo::filled(&[MODULE, QUIET]);
    let mut browser = demo.clerk();
    browser.visit("list/demo.job")?;
    let totals = ["", "₩100", "₩200", "$5.50", "₩400"];
    assert_eq!(column(&browser, "total"), totals);
    assert!(column(&browser, "weight").iter().all(|cell| cell != "0"));
    // The sum below the list says it all the same.
    browser.visit("list/demo.job?q=J5")?;
    assert_eq!(text_at(&browser, "/totals/total"), "₩0");
    Ok(())
}

/// Hours are read with one digit less than they have.
const DONE: Module = Module {
    models: |b: &mut Builder| {
        b.extend("demo.job")
            .field("rate", decimal("시급").shown_digits(1))
            .done()
    },
    screens: |s: &mut Screens| {
        s.change_list("demo.job", |list| {
            list.without_column("date")
                .column(Column::new("date").due_while(field("state").ne("done")))
                .columns(&["rate"])
        });
    },
    admin: mui::no_screens,
};

#[test]
fn what_is_finished_is_not_overdue() -> Res<()> {
    let demo = Demo::filled(&[MODULE, DONE]);
    let mut browser = demo.clerk();
    browser.visit("list/demo.job")?;
    let days = ["", "오늘", "4일 지남", "80일 지남", "2026-10-05"];
    assert_eq!(column(&browser, "date"), days);
    browser.save(env!("CARGO_TARGET_TMPDIR"), "list_due")
}

#[test]
fn an_average_is_read_with_fewer_digits_than_it_has() -> Res<()> {
    let demo = Demo::filled(&[MODULE, DONE]);
    let known = [
        ("J1", "1250.96", "1,251"),
        ("J2", "12.345678", "12.3"),
        ("J3", "0.004", "0.004"),
    ];
    for (name, rate, _) in known {
        demo.run(|tx| {
            let job = named(tx, "demo.job", name)?;
            tx.write("demo.job", &[job], vals! { "rate" => Dec::parse(rate)? })
        })?;
    }
    let mut browser = demo.clerk();
    for (name, _, wanted) in known {
        browser.visit(&format!("list/demo.job?q={name}"))?;
        assert_eq!(column(&browser, "rate"), [wanted]);
    }
    Ok(())
}

#[test]
fn what_is_behind_an_empty_or_a_hidden_link_is_blank() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job")?;
    // The clerk may know the name of the partner of J4, but nothing else of it. J5 has none.
    assert_eq!(
        column(&browser, "partner_id.points"),
        ["", "7", "7", "7", ""]
    );
    let mut browser = demo.boss();
    browser.visit("list/demo.job?facets=state:done")?;
    assert_eq!(column(&browser, "partner_id.points"), ["99"]);
    Ok(())
}

#[test]
fn the_first_mark_that_fits_gives_a_row_its_tone() -> Res<()> {
    let demo = Demo::new();
    let tone = |browser: &mui::testing::Browser, row: usize| {
        text_at(browser, &format!("/rows/{row}/tone"))
    };
    let mut browser = demo.boss();
    browser.visit("list/demo.job?sort=name.asc")?;
    // J1 is dear, J2 is urgent and also open.
    assert_eq!([tone(&browser, 0), tone(&browser, 1)], ["bad", "warn"]);
    let mut browser = demo.clerk();
    browser.visit("list/demo.job?sort=name.asc")?;
    // The color would tell the clerk what the repair costs.
    assert_eq!([tone(&browser, 0), tone(&browser, 1)], ["-", "warn"]);
    Ok(())
}

/// Ninety jobs in three states, so that many are equal in every column but the name.
fn ninety() -> Demo {
    let demo = Demo::empty();
    demo.run(|tx| {
        let currency = named(tx, "res.currency", "KRW")?;
        let mut rows = Vec::new();
        // Not made in the order of their names.
        for number in (0..90).step_by(2).chain((1..90).step_by(2)) {
            let name = format!("N{number:02}");
            let state = ["draft", "open", "done"][number % 3];
            rows.push(vals! { "name" => name, "state" => state, "currency_id" => currency });
        }
        tx.create_many("demo.job", rows).map(|_| ())
    })
    .unwrap();
    demo
}

#[test]
fn pages_follow_each_other_without_gaps_or_repeats() -> Res<()> {
    let demo = ninety();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job?sort=state.desc")?;
    let mut names = Vec::new();
    for page in 0..3 {
        browser.put("main", "/list/offset", Json::from(page * 40));
        browser.press("main", "table", "onQuery", &[])?;
        assert_eq!(number(&browser, "/list/offset"), page * 40);
        assert_eq!(number(&browser, "/count"), 90);
        names.extend(column(&browser, "name"));
    }
    assert_eq!(names.len(), 90);
    // Equal states keep the order of the list, by name.
    for state in names.chunks(30) {
        assert!(state.is_sorted(), "{state:?}");
    }
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 90);
    Ok(())
}

#[test]
fn an_offset_that_is_too_large_or_between_pages_becomes_a_page() -> Res<()> {
    let demo = ninety();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job?offset=100000")?;
    assert_eq!(column(&browser, "name").len(), 10);
    assert_eq!(number(&browser, "/list/offset"), 80);
    assert_eq!(browser.location(), "list/demo.job?offset=80");
    browser.visit("list/demo.job?offset=57")?;
    assert_eq!(number(&browser, "/list/offset"), 40);
    for offset in [Json::from(-5i64), Json::from("x"), Json::Null] {
        browser.put("main", "/list/offset", offset);
        browser.press("main", "table", "onQuery", &[])?;
        assert_eq!(number(&browser, "/list/offset"), 0);
    }
    Ok(())
}

#[test]
fn a_press_on_a_heading_sorts() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job")?;
    browser.put("main", "/list/sort", Json::from("total asc"));
    let answer = browser.press("main", "table", "onQuery", &[])?;
    assert_eq!(column(&browser, "name"), ["J5", "J3", "J1", "J2", "J4"]);
    assert_eq!(browser.location(), "list/demo.job?sort=total.asc");
    // Only data comes back, so the search field stays as it is.
    let is_data = |message: &Json| message.get("updateDataModel").is_some();
    assert!(answer.iter().all(is_data));
    // By the name of the partner, not by its number.
    browser.put("main", "/list/sort", Json::from("partner_id desc"));
    browser.press("main", "table", "onQuery", &[])?;
    let partners = ["", "비밀상사", "박가네", "김가네", "김가네"];
    assert_eq!(column(&browser, "partner_id"), partners);
    Ok(())
}

#[test]
fn only_what_the_kernel_can_sort_quickly_is_sortable() -> Res<()> {
    let demo = Demo::new();
    let mut browser = demo.clerk();
    browser.visit("list/demo.job")?;
    let table = browser.component("main", "table").unwrap();
    let mut sortable = Vec::new();
    for column in table.arr("columns")? {
        if column.get("sortable").is_some() {
            sortable.push(column.str("field")?);
        }
    }
    // Not the tags, and not the weight, which is computed for each reading.
    let expected = [
        "name",
        "partner_id",
        "state",
        "date",
        "total",
        "hours",
        "partner_id.points",
        "is_urgent",
    ];
    assert_eq!(sortable, expected);
    for sort in [
        "weight asc",
        "tag_ids asc",
        "id asc",
        "name",
        "name up",
        "name asc, cost asc",
    ] {
        browser.put("main", "/list/sort", Json::from(sort));
        browser.press("main", "table", "onQuery", &[])?;
        assert_eq!(browser.notice(), "없는 조건입니다.", "{sort}");
    }
    Ok(())
}

#[test]
fn an_empty_list_says_what_to_do() -> Res<()> {
    let demo = Demo::empty();
    demo.run(|tx| {
        let all = tx.search("demo.partner", Domain::All)?;
        tx.delete("demo.partner", &all)
    })?;
    let mut browser = demo.clerk();
    browser.visit("list/demo.partner")?;
    assert_eq!(
        text_at(&browser, "/empty"),
        "거래처가 없습니다. 새로 만드십시오."
    );
    assert!(browser.data("main", "/totals").as_obj().unwrap().is_empty());
    // It is not the condition that hides something.
    browser.visit("list/demo.partner?q=%EA%B9%80")?;
    assert_eq!(
        text_at(&browser, "/empty"),
        "거래처가 없습니다. 새로 만드십시오."
    );
    demo.run(|tx| tx.create("demo.partner", vals! { "name" => "박" }))?;
    browser.visit("list/demo.partner?q=%EA%B9%80")?;
    assert!(text_at(&browser, "/empty").starts_with("조건에 맞는 것이 없습니다."));
    Ok(())
}

#[test]
fn archived_records_count_where_they_are_shown() -> Res<()> {
    let demo = Demo::empty();
    demo.run(|tx| {
        let kim = named(tx, "demo.partner", "김가네")?;
        let vals = vals! { "active" => false, "points" => 30, "city" => "부산" };
        tx.write("demo.partner", &[kim], vals)
    })?;
    let mut browser = demo.clerk();
    browser.visit("list/demo.partner")?;
    assert_eq!(column(&browser, "name"), ["박가네"]);
    assert_eq!(text_at(&browser, "/totals/points"), "7");
    browser.visit("list/demo.partner?facets=stored")?;
    assert_eq!(column(&browser, "name"), ["김가네"]);
    assert_eq!(text_at(&browser, "/totals/points"), "30");
    browser.visit("list/demo.partner?facets=stored&group=city")?;
    browser.put("main", "/list/open", strings(&["부산"]));
    browser.press("main", "table", "onQuery", &[])?;
    let name = browser.data("main", "/groups/0/rows/0/cells/name");
    assert_eq!(name, Json::from("김가네"));
    Ok(())
}

#[test]
fn a_related_amount_has_the_currency_of_the_original() -> Res<()> {
    let demo = Demo::new();
    let (won, dollar) = (demo.id("J2"), demo.id("J3"));
    demo.run(|tx| {
        for (name, job) in [("나사", won), ("벨트", dollar)] {
            tx.create("demo.part", vals! { "name" => name, "job_id" => job })?;
        }
        Ok(())
    })?;
    let mut browser = demo.clerk();
    browser.visit("list/demo.part")?;
    for path in ["price", "job_id.total"] {
        assert_eq!(column(&browser, path), ["₩200", "$5.50"]);
        let total = browser.data("main", "/totals");
        assert_eq!(shown(total.get(path)), "₩200 · $5.50");
    }
    Ok(())
}
