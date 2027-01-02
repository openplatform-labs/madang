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
