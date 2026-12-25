use crate::setup::{empty, step};
use app_stock::{demo, reorder};
use mbase::Res;
use mkernel::*;

#[test]
fn the_demo_is_a_living_warehouse() -> Res<()> {
    let mut db = empty()?;
    step(&mut db, demo::load)?;
    // As at the next start.
    step(&mut db, demo::load)?;
    step(&mut db, |tx| {
        let is = |name: &str, value: &str| field(name).eq(value);
        for (model, domain, at_least) in [
            (
                "stock.transfer",
                is("kind", "in").and(is("state", "done")),
                8,
            ),
            (
                "stock.transfer",
                is("kind", "out").and(is("state", "done")),
                12,
            ),
            ("stock.transfer", is("state", "ready"), 4),
            ("stock.transfer", is("state", "partial"), 2),
            ("stock.transfer", is("state", "draft"), 1),
            ("stock.transfer", is("kind", "scrap"), 1),
            ("stock.transfer", field("backorder_of_id").is_set(), 2),
            ("stock.transfer", field("return_of_id").is_set(), 3),
            ("stock.count", is("state", "open"), 4),
            ("stock.count", is("state", "counted"), 1),
            ("stock.lot", Domain::All, 10),
            ("stock.quant", Domain::All, 25),
            ("stock.reorder", field("suggested").gt(0), 3),
        ] {
            let count = tx.count(model, domain)?;
            assert!(count >= at_least, "{model}: {count} and not {at_least}");
            assert!(count < 60, "{model} was loaded twice: {count}");
        }
        let company = tx.xid("base.company")?;
        let needs = tx.in_company(Some(company), |tx| reorder::needs(tx, None))?;
        assert!(needs.len() >= 3);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn it_took_eight_weeks_of_working_days() -> Res<()> {
    let mut db = empty()?;
    step(&mut db, |tx| {
        demo::load(tx)?;
        let mut first = tx.today();
        for id in tx.search("stock.transfer", field("state").eq("done"))? {
            let date = tx.date("stock.transfer", id, "done_date")?;
            let date = date.unwrap_or(first);
            assert!(date.weekday() < 6, "somebody works on {}", date.korean());
            first = first.min(date);
        }
        let days = tx.today().days_since(first);
        assert!((49..60).contains(&days), "{days}");
        Ok(())
    })
}
