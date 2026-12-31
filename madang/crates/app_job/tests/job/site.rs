//! Material on its way to a project.

use crate::setup::*;
use app_job::{OF, OWNER, site};
use mbase::Res;
use mkernel::*;

#[test]
fn what_goes_to_the_site_needs_an_element() -> Res<()> {
    let mut db = db()?;
    let words = refusal(step(&mut db, |tx| {
        let (own, shop) = setup(tx)?;
        let steel = product(tx, "강판", "0")?;
        let order = buy(tx, shop, own, &[(steel, "2", "500")])?;
        receive(tx, order, &["2"])?;
        plan_to_site(tx, None, steel, "1")
    }));
    assert!(words.contains("'작업'을 골라야 합니다"), "{words}");
    close(db)
}

/// Whoever is in charge asks, and the warehouse sends.
#[test]
fn material_is_asked_for_and_sent() -> Res<()> {
    let mut db = db()?;
    let (own, job, warehouse, chief) = step(&mut db, |tx| {
        let (own, shop) = setup(tx)?;
        let steel = product(tx, "강판", "0")?;
        let order = buy(tx, shop, own, &[(steel, "10", "1000")])?;
        receive(tx, order, &["6"])?;
        let job = tx.link(ELEMENT, own, "job_id")?.unwrap();
        let chief = tx.link(JOB, job, "user_id")?.unwrap();
        let group = tx.find("res.groups", field("code").eq(OWNER))?.unwrap();
        tx.set("res.users", chief, "group_ids", vec![group])?;
        let warehouse = tx.find("stock.warehouse", Domain::All)?.unwrap();
        Ok((own, job, warehouse, Ctx::user(chief)))
    })?;
    let source = step(&mut db, |tx| {
        let came = field(OF).eq(own).and(field("state").eq("done"));
        Ok(tx.find(STOCK_MOVE, came)?.unwrap())
    })?;
    let ask = |tx: &mut Tx, quantity: i64| {
        let row = Cmd::Create(vals! { "id" => source, "quantity" => quantity });
        let args = vals! { "warehouse_id" => warehouse, "rows" => vec![row] };
        tx.run_action(JOB, "issue", &[job], &args)
    };
    let words = refusal(db.run(&chief, |tx| ask(tx, 7)));
    assert!(words.contains("6까지 투입할 수 있습니다"), "{words}");
    let told = db.run(&chief, |tx| ask(tx, 4))?;
    assert!(matches!(told, Outcome::Notice(_)), "{told:?}");
    // What was asked for already can't be asked for twice.
    let words = refusal(db.run(&chief, |tx| ask(tx, 3)));
    assert!(words.contains("2까지 투입할 수 있습니다"), "{words}");
    step(&mut db, |tx| {
        assert_eq!(told_of(tx, own)?, ["4000", "6000", "0"]);
        let place = site::place(tx)?;
        let asked = tx
            .find("stock.transfer", field("target_id").eq(place))?
            .unwrap();
        finish(tx, asked)?;
        assert_eq!(told_of(tx, own)?, ["4000", "2000", "4000"]);
        // On the account that is for this.
        let account = site::account(tx)?;
        let lines = tx.search(ITEM, field("account_id").eq(account))?;
        assert_eq!(tx.sum(ITEM, &lines, "balance")?, dec("4000"));
        Ok(())
    })?;
    close(db)
}

fn told_of(tx: &mut Tx, own: i64) -> Res<[String; 3]> {
    told(tx, own)
}
