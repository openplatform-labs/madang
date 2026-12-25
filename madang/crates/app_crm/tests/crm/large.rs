//! No chance is so large that the board and the reports of others can't add it up any more.

use crate::setup::*;
use app_crm::lead;
use mbase::{Dec, Res};

#[test]
fn huge_expectations_leave_the_pages_of_others_alone() -> Res<()> {
    let office = Office::new()?;
    for name in ["하나", "둘", "셋"] {
        let id = office.chance(office.ann, name, 1000)?;
        for amount in ["1000000000000", "800000000000000"] {
            let words = office.as_user(office.ann, |tx| {
                let amount = Dec::parse(amount)?;
                Ok(refusal(tx.attempt(|tx| {
                    tx.set(lead::MODEL, id, "expected_revenue", amount)
                })))
            })?;
            assert!(
                words.contains("'예상 매출'") && words.contains("너무 큽니다"),
                "{words}"
            );
        }
    }
    let mut browser = office.browser(office.boss)?;
    browser.visit("report/crm.forecast")?;
    Ok(())
}
