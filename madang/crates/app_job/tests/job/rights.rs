//! Who sees which projects, and who sees what they cost.

use crate::setup::*;
use app_account::entry;
use app_job::cost::figures;
use app_job::{MANAGER, OF, OWNER, USER};
use mbase::Res;
use mkernel::*;

struct Staff {
    chief: Ctx,
    other: Ctx,
    member: Ctx,
    boss: Ctx,
    buyer: Ctx,
    keeper: Ctx,
    clerk: Ctx,
    own: i64,
    job: i64,
}

fn person(tx: &mut Tx, login: &str, group: &str) -> Res<i64> {
    let group = tx.find("res.groups", field("code").eq(group))?.unwrap();
    let vals = vals! {
        "name" => login, "login" => login, "password" => "x", "group_ids" => vec![group],
    };
    tx.create("res.users", vals)
}

fn office() -> Res<(Db, Staff)> {
    let mut db = db()?;
    let staff = step(&mut db, |tx| {
        let chief = person(tx, "chief", OWNER)?;
        let member = person(tx, "member", USER)?;
        let vals = vals! {
            "name" => "비밀 설비", "user_id" => chief, "member_ids" => vec![member],
        };
        let job = tx.create(JOB, vals)?;
        let own = part(tx, job, "제작")?;
        let shop = vendor(tx, "가온지업")?;
        let work = service(tx, "제작")?;
        let order = buy(tx, shop, own, &[(work, "2", "7654321")])?;
        let bill = draft(tx, order, "1", TODAY)?;
        entry::post(tx, &[bill])?;
        Ok(Staff {
            chief: Ctx::user(chief),
            member: Ctx::user(member),
            other: Ctx::user(person(tx, "other", OWNER)?),
            boss: Ctx::user(person(tx, "boss", MANAGER)?),
            buyer: Ctx::user(person(tx, "buyer", app_purchase::USER)?),
            keeper: Ctx::user(person(tx, "keeper", app_stock::USER)?),
            clerk: Ctx::user(person(tx, "clerk", app_base::USER)?),
            own,
            job,
        })
    })?;
    Ok((db, staff))
}

fn seen(db: &mut Db, ctx: &Ctx, model: &str) -> usize {
    db.run(ctx, |tx| Ok(tx.search(model, Domain::All)?.len()))
        .unwrap_or(0)
}

#[test]
fn everybody_sees_the_projects_that_are_theirs() -> Res<()> {
    let (mut db, staff) = office()?;
    for (ctx, jobs, costs) in [
        (&staff.chief, 1, 2),
        (&staff.boss, 1, 2),
        (&staff.member, 1, 0),
        (&staff.other, 0, 0),
        (&staff.buyer, 1, 0),
        (&staff.keeper, 1, 0),
        (&staff.clerk, 0, 0),
    ] {
        assert_eq!(seen(&mut db, ctx, JOB), jobs, "{ctx:?}");
        assert_eq!(seen(&mut db, ctx, ELEMENT), jobs, "{ctx:?}");
        assert_eq!(seen(&mut db, ctx, COST), costs, "{ctx:?}");
    }
    // The chief sees the lines behind the numbers, and nobody else's.
    let chief = seen(&mut db, &staff.chief, ITEM);
    let cost = db.run(&staff.chief, |tx| {
        let row = tx.find(COST, field("element_id").eq(staff.own))?.unwrap();
        tx.dec(COST, row, "spent")
    })?;
    assert_eq!(cost, dec("7654321"));
    assert_eq!(chief, 1);
    assert_eq!(seen(&mut db, &staff.other, ITEM), 0);
    assert_eq!(seen(&mut db, &staff.member, ITEM), 0);
    assert_eq!(seen(&mut db, &staff.member, LINE), 0);
    Ok(())
}

/// Neither by a path from what somebody may see, nor by a sum, nor by asking for those above an amount.
#[test]
fn no_way_leads_around() -> Res<()> {
    let (mut db, staff) = office()?;
    for ctx in [&staff.member, &staff.buyer, &staff.keeper, &staff.other] {
        let row = step(&mut db, |tx| {
            Ok(tx.find(COST, field("element_id").eq(staff.own))?.unwrap())
        })?;
        assert!(db.run(ctx, |tx| tx.dec(COST, row, "spent")).is_err());
        assert!(db.run(ctx, |tx| tx.sum(COST, &[row], "known")).is_err());
        let asked = field("cost_ids.spent").gt(1);
        let found = db.run(ctx, |tx| tx.search(JOB, asked));
        assert!(found.map(|own| own.is_empty()).unwrap_or(true), "{ctx:?}");
    }
    Ok(())
}

/// A refusal is read by whoever caused it.
#[test]
fn a_refusal_does_not_name_a_project_of_others() -> Res<()> {
    let (mut db, staff) = office()?;
    let result = db.run(&staff.other, |tx| {
        tx.run_action(JOB, "issue", &[staff.job], &Vals::new())
    });
    let words = format!("{:?}", result.err());
    assert!(!words.contains("비밀"), "{words}");
    assert!(words != "None");
    let result = db.run(&staff.other, |tx| tx.set(ELEMENT, staff.own, "name", "x"));
    let words = format!("{:?}", result.err());
    assert!(!words.contains("비밀") && words != "None", "{words}");
    Ok(())
}

#[test]
fn a_chief_changes_only_their_own() -> Res<()> {
    let (mut db, staff) = office()?;
    db.run(&staff.chief, |tx| tx.set(JOB, staff.job, "name", "설비"))?;
    for ctx in [&staff.member, &staff.buyer, &staff.keeper] {
        assert!(
            db.run(ctx, |tx| tx.set(JOB, staff.job, "name", "x"))
                .is_err()
        );
        assert!(db.run(ctx, |tx| part(tx, staff.job, "x")).is_err());
    }
    db.run(&staff.other, |tx| {
        let job = tx.create(JOB, vals! { "name" => "내 일" })?;
        part(tx, job, "작업")?;
        assert_eq!(tx.search(COST, Domain::All)?.len(), 2);
        Ok(())
    })?;
    // Giving one's own project away or taking one is not a way to see more.
    assert!(
        db.run(&staff.other, |tx| {
            let me = tx.uid();
            tx.set(JOB, staff.job, "user_id", me)
        })
        .is_err()
    );
    close(db)
}

/// The buyer can say for which element an order is, and the element of another company is none.
#[test]
fn documents_choose_only_from_their_company() -> Res<()> {
    let (mut db, staff) = office()?;
    let there = step(&mut db, |tx| {
        let company = tx.create("res.company", vals! { "name" => "다른 회사" })?;
        let user = person(tx, "far", OWNER)?;
        let vals = vals! { "name" => "먼 일", "company_id" => company, "user_id" => user };
        let job = tx.create(JOB, vals)?;
        part(tx, job, "작업")
    })?;
    db.run(&staff.buyer, |tx| {
        let shop = tx
            .find("res.partner", field("name").eq("가온지업"))?
            .unwrap();
        let work = tx.find("product.product", Domain::All)?.unwrap();
        let made = order(tx, shop, &[(work, "1", "10")])?;
        let line = lines(tx, made)?[0];
        tx.set(LINE, line, OF, staff.own)?;
        assert!(tx.attempt(|tx| tx.set(LINE, line, OF, there)).is_err());
        assert!(tx.search(ELEMENT, field("id").eq(there))?.is_empty());
        Ok(())
    })?;
    step(&mut db, |tx| figures(tx, there))?;
    close(db)
}

/// Even if the administrator lets every field of the projects leave for a machine that writes drafts, it gets only what
/// whoever asks may see.
#[test]
fn a_draft_is_not_written_from_the_amounts_of_others() -> Res<()> {
    let (mut db, staff) = office()?;
    let (machine, connection) = step(&mut db, |tx| {
        for (model, names) in [
            (JOB, vec!["name", "code", "note"]),
            (ELEMENT, vec!["name", "number"]),
            (COST, vec!["promised", "kept", "spent", "known"]),
        ] {
            for name in names {
                let vals = vals! { "model" => model, "what" => "field", "field" => name };
                tx.create("ir.outgoing", vals)?;
            }
        }
        let vals = vals! {
            "name" => "기계",
            "company_id" => tx.xid("base.company")?,
            "task_ids" => tx.search("ir.task", field("name").eq("draft/text"))?,
        };
        let connection = tx.create("ir.connection", vals)?;
        tx.new_token(connection)?;
        let account = tx.link("ir.connection", connection, "user_id")?.unwrap();
        Ok((Ctx::user(account), connection))
    })?;
    let row = step(&mut db, |tx| {
        Ok(tx.find(COST, field("element_id").eq(staff.own))?.unwrap())
    })?;
    let mut told = |ctx: &Ctx| -> Res<(usize, String)> {
        let (mut count, mut all) = (0, String::new());
        for (model, id) in [(JOB, staff.job), (ELEMENT, staff.own), (COST, row)] {
            // Refused where they can't read it.
            let _ = db.run(ctx, |tx| tx.ask_draft(model, id, "줄여 줘"));
            while let Some(order) = db.run(&machine, |tx| tx.take_draft(connection))? {
                count += 1;
                all.push_str(&format!("{:?}", order.goods).replace(',', ""));
            }
        }
        Ok((count, all))
    };
    let (count, all) = told(&staff.chief)?;
    assert!(count == 3 && all.contains("7654321"), "{all}");
    for ctx in [&staff.member, &staff.buyer, &staff.keeper] {
        let (count, all) = told(ctx)?;
        assert!(count == 2 && !all.contains("7654321"), "{all}");
    }
    for ctx in [&staff.other, &staff.clerk] {
        assert_eq!(told(ctx)?, (0, String::new()));
    }
    Ok(())
}

/// In charge of projects, but only a member of this one: it can be read, and its material stays where it is.
#[test]
fn a_member_does_not_send_material() -> Res<()> {
    let (mut db, staff) = office()?;
    step(&mut db, |tx| {
        let other = tx.find("res.users", field("login").eq("other"))?.unwrap();
        let members = tx.links(JOB, staff.job, "member_ids")?;
        let all: Vec<i64> = members.into_iter().chain([other]).collect();
        tx.set(JOB, staff.job, "member_ids", all)
    })?;
    db.run(&staff.other, |tx| tx.text(JOB, staff.job, "name"))?;
    let issue = |tx: &mut Tx| tx.run_action(JOB, "issue", &[staff.job], &Vals::new());
    assert!(db.run(&staff.other, issue).is_err());
    assert!(db.run(&staff.chief, issue).is_ok());
    close(db)
}
