use crate::setup::*;
use app_account::entry::{LINE, MODEL};
use app_account::{USER, demo};
use mbase::{Dec, Res};
use mkernel::*;

#[test]
fn the_demo_is_eight_weeks_of_a_company_that_earns_a_little() -> Res<()> {
    let mut office = Office::with_demo()?;
    office.run(|tx| {
        let first = tx.today().add_days(-56)?;
        assert_eq!(tx.count(MODEL, field("date").lt(first))?, 0);
        assert_eq!(tx.count(MODEL, field("date").gt(tx.today()))?, 0);
        for week in 0..8i32 {
            let start = first.add_days(week.saturating_mul(7))?;
            let week = field("date")
                .ge(start)
                .and(field("date").lt(start.add_days(7)?));
            assert!(tx.count(MODEL, week)? >= 3, "nothing happened from {start}");
        }
        let result = field("state")
            .eq("posted")
            .and(field("account_id.group").is_in(["income", "expense"]));
        let lines = tx.search(LINE, result)?;
        let result = tx.sum(LINE, &lines, "balance")?.neg()?;
        assert!(result.is_positive(), "{result}");
        // Everything that a screen can show is there.
        for state in ["not_paid", "partial", "paid"] {
            assert!(
                tx.count(MODEL, field("payment_state").eq(state))? > 0,
                "{state}"
            );
        }
        assert_eq!(
            tx.count("account.match", field("exchange_move_id").is_set())?,
            1
        );
        let cash = field("state")
            .eq("posted")
            .and(field("account_type").eq("cash"));
        let cash = tx.search(LINE, cash)?;
        assert!(tx.sum(LINE, &cash, "balance")? > Dec::ZERO);
        Ok(())
    })?;
    office.db.audit()
}

#[test]
fn the_demo_is_loaded_once_and_its_accountant_works_with_it() -> Res<()> {
    let mut office = Office::with_demo()?;
    let count = |tx: &mut Tx| tx.count(MODEL, Domain::All);
    let before = office.run(count)?;
    office.run(demo::load)?;
    assert_eq!(office.run(count)?, before);
    let accountant = office.run(|tx| app_base::demo::user(tx, "account"))?;
    office.db.run(&Ctx::user(accountant), |tx| {
        assert!(tx.has_group(USER)?);
        assert_eq!(tx.count(MODEL, Domain::All)?, before);
        Ok(())
    })
}
