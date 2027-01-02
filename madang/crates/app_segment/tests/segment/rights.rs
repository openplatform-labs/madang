//! Who sees and who decides, and what the screens show.

use crate::setup::*;
use app_account::entry;
use app_segment::shift::MOVED;
use mui::testing::{Browser, open, user};

const FOLDER: &str = env!("CARGO_TARGET_TMPDIR");

#[test]
fn only_the_managers_of_the_books_decide() -> Res<()> {
    let (mut db, _) = db()?;
    let (firm, people) = step(&mut db, |tx| {
        let firm = firm(tx)?;
        let mut people = Vec::new();
        for (login, group) in [
            ("boss", app_account::MANAGER),
            ("clerk", app_account::USER),
            ("reader", app_account::READER),
            ("dealer", app_crm::OWN),
        ] {
            let vals = vals! { "name" => login, "login" => login, "password" => "x" };
            let id = tx.create("res.users", vals)?;
            app_base::user::add_groups(tx, id, &[group])?;
            people.push(Ctx::user(id));
        }
        Ok((firm, people))
    })?;
    for (place, ctx) in people.iter().enumerate() {
        // Whoever has to choose one sees their names.
        let seen = db.run(ctx, |tx| Ok(tx.search(SEGMENT, Domain::All)?.len()))?;
        assert!(seen >= 3);
        let is_boss = place == 0;
        let made = db.run(ctx, |tx| {
            tx.create(SEGMENT, vals! { "name" => format!("새 {place}") })
        });
        assert_eq!(made.is_ok(), is_boss, "{place}");
        let given = db.run(ctx, |tx| {
            let id = tx.find(FIRST, Domain::All)?.unwrap_or(1);
            tx.set(FIRST, id, OF, firm.machines)
        });
        assert_eq!(given.is_ok(), is_boss, "{place}");
    }
    let item = step(&mut db, |tx| {
        let made = cost(tx, "6010", 700, Some(firm.parts), TODAY)?;
        entry::post(tx, &[made])?;
        Ok(counted(tx, made)?[0])
    })?;
    let args = vals! { "segment" => firm.machines, "date" => day(TODAY), "reason" => "잘못 적음" };
    for (ctx, may) in [(&people[2], false), (&people[3], false), (&people[1], true)] {
        let done = db.run(ctx, |tx| {
            tx.run_action(ITEM, "move_segment", &[item], &args)
        });
        assert_eq!(done.is_ok(), may, "{done:?}");
    }
    // Nobody can write the mark of a move by hand.
    let marked = db.run(&people[1], |tx| {
        let made = cost(tx, "6010", 700, None, TODAY)?;
        let line = counted(tx, made)?[0];
        let seen = tx.int(MOVE, made, "write_seq")?;
        let edits = vals! { "line_ids" => vec![Cmd::Update(line, vals! { MOVED => item })] };
        tx.save(MOVE, Some(made), seen, edits)
    });
    assert!(marked.is_err());
    db.audit()
}

#[test]
fn the_screens_open_and_move() -> Res<()> {
    let app = open(&MODULES)?;
    let boss = user(&app, "boss", &[app_account::MANAGER])?;
    let (firm, made, item) = app.run(&Ctx::system(), |tx| {
        let firm = firm(tx)?;
        let made = cost(tx, "6010", 700, Some(firm.parts), TODAY)?;
        entry::post(tx, &[made])?;
        Ok((firm, made, counted(tx, made)?[0]))
    })?;
    let mut boss = Browser::of(&app, boss)?;
    for route in [
        "list/segment.segment".to_string(),
        format!("form/segment.segment/{}", firm.parts),
        "form/segment.segment/new".to_string(),
        "list/segment.first".to_string(),
        "form/segment.first/new".to_string(),
        "list/account.settings".to_string(),
        "form/account.settings/1".to_string(),
        format!("form/account.move/{made}"),
        "list/account.move.line".to_string(),
        format!("form/account.move.line/{item}"),
    ] {
        boss.visit(&route)?;
        let notice = boss.data("main", "/notice");
        assert_eq!(notice.as_str().unwrap_or(""), "", "{route}");
        boss.save(FOLDER, &route.replace('/', "_"))?;
    }
    assert!(format!("{:?}", boss.data("main", "")).contains("부품사업부"));
    Ok(())
}

#[test]
fn whoever_reads_the_books_reads_it_and_opens_what_is_missing() -> Res<()> {
    let app = open(&MODULES)?;
    let reader = user(&app, "reader", &[app_account::READER])?;
    let dealer = user(&app, "dealer", &[app_crm::OWN])?;
    let missing = app.run(&Ctx::system(), |tx| {
        let firm = firm(tx)?;
        let mut missing = 0;
        for own in [Some(firm.parts), None] {
            let made = cost(tx, "6010", 700, own, TODAY)?;
            entry::post(tx, &[made])?;
            missing = counted(tx, made)?[0];
        }
        Ok(missing)
    })?;
    let mut other = Browser::of(&app, dealer)?;
    other.visit("report/segment.income")?;
    let shown = format!("{:?}", other.data("main", ""));
    assert!(
        !shown.contains("부품사업부") && !shown.contains("회사"),
        "{shown}"
    );

    let mut reader = Browser::of(&app, reader)?;
    reader.visit("report/segment.income")?;
    reader.save(FOLDER, "report_segment.income")?;
    assert!(format!("{:?}", reader.components("main")).contains(NOTHING));
    let rows = reader.data("main", "/rows");
    let rows = rows.as_arr().unwrap();
    let id = rows.last().unwrap().str("id")?.to_string();
    let cell = ("field", "c0");
    reader.press("main", "table", "onOpen", &[("id", &id), cell])?;
    let found = reader.data("main", "/rows");
    let found = found.as_arr().unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].str("id")?, missing.to_string());
    reader.visit("list/account.move.line?facets=no_segment")?;
    assert_eq!(reader.data("main", "/rows").as_arr().unwrap().len(), 1);
    Ok(())
}

#[test]
fn a_column_with_others_below_leads_into_them() -> Res<()> {
    let app = open(&MODULES)?;
    let reader = user(&app, "reader", &[app_account::READER])?;
    let above = app.run(&Ctx::system(), |tx| {
        firm(tx)?;
        let company = tx.xid("base.company")?;
        let above = segment(tx, "가")?;
        for place in 0..13i64 {
            let vals = vals! {
                "name" => format!("가 {place:02}"), "company_id" => company, "parent_id" => above,
            };
            let own = tx.create(SEGMENT, vals)?;
            let made = cost(tx, "6010", 100, Some(own), TODAY)?;
            entry::post(tx, &[made])?;
        }
        Ok(above)
    })?;
    let mut reader = Browser::of(&app, reader)?;
    reader.visit("report/segment.income")?;
    let rows = reader.data("main", "/rows");
    let id = rows.as_arr().unwrap()[0].str("id")?.to_string();
    reader.press("main", "table", "onOpen", &[("id", &id), ("field", "c1")])?;
    let place = reader.location();
    assert!(place.contains(&format!("segment={above}")), "{place}");
    assert!(format!("{:?}", reader.components("main")).contains("그 밖의 부문 2곳"));
    Ok(())
}
