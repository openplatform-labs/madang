//! A thousand things that happen in no order.

use crate::setup::*;
use app_account::entry;
use app_job::cost::figures;
use app_purchase::bill::{What, create};
use app_stock::{complete, returns};
use mbase::{Dec, Error, Res};
use mkernel::*;

/// Orders, receipts, bills, refunds, ways back and issues by chance. No amount is lost or there twice: what was
/// promised, kept and spent is always what was ordered, as long as every price is that of the order.
#[test]
fn nothing_is_lost_by_chance() -> Res<()> {
    let mut db = db()?;
    let mut seed = 20_261_231u64;
    let mut dice = move |sides: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % sides
    };
    let (own, shop, steel, work) = step(&mut db, |tx| {
        let (own, shop) = setup(tx)?;
        Ok((own, shop, product(tx, "강판", "0")?, service(tx, "제작")?))
    })?;
    let mut ordered = Dec::ZERO;
    let mut orders: Vec<i64> = Vec::new();
    let mut done = [0usize; 6];
    for turn in 0..1000 {
        let what = if orders.is_empty() {
            0
        } else {
            dice(6) as usize
        };
        let pick = if orders.is_empty() {
            0
        } else {
            orders[dice(orders.len() as u64) as usize]
        };
        let count = (1 + dice(9)).to_string();
        // Something may not be possible just now, such as a bill for nothing.
        let result = step(&mut db, |tx| {
            match what {
                0 => {
                    let order = buy(
                        tx,
                        shop,
                        own,
                        &[
                            (steel, count.as_str(), "1000"),
                            (work, count.as_str(), "700"),
                        ],
                    )?;
                    return Ok(Some((order, dec(&count).mul(dec("1700"))?)));
                }
                1 => {
                    // More than was ordered may come, and is then more than was promised. Here it doesn't.
                    let line = lines(tx, pick)?[0];
                    let open = tx.dec(LINE, line, "to_receive")?.min(dec(&count));
                    if !open.is_positive() {
                        return Err(Error::Invalid("none".into()));
                    }
                    receive(tx, pick, &[&open.to_string()])?;
                }
                2 => {
                    let made = create(tx, &[pick], What::Owed, Some(day(TODAY)), "")?;
                    if dice(2) == 0 {
                        entry::post(tx, &made)?;
                    }
                }
                3 => {
                    to_site(tx, own, steel, &count)?;
                }
                4 => {
                    let bills = tx.search(
                        MOVE,
                        field("item_ids.purchase_line_id.order_id")
                            .eq(pick)
                            .and(field("state").eq("posted"))
                            .and(field("kind").eq("purchase_bill")),
                    )?;
                    let Some(bill) = bills.first() else {
                        return Err(Error::Invalid("none".into()));
                    };
                    tx.run_action(MOVE, "reverse", &[*bill], &vals! { "date" => day(TODAY) })?;
                }
                _ => {
                    let Some(went) = tx.find(
                        "stock.transfer",
                        field("target_id.kind")
                            .eq("job")
                            .and(field("state").eq("done")),
                    )?
                    else {
                        return Err(Error::Invalid("none".into()));
                    };
                    let moved = tx.links("stock.transfer", went, "move_ids")?[0];
                    let back = returns::create(tx, went, &[(moved, dec("1"))])?;
                    let today = tx.today();
                    complete::complete(tx, back, today)?;
                }
            }
            Ok(None)
        });
        match result {
            Ok(made) => {
                done[what] += 1;
                if let Some((order, amount)) = made {
                    orders.push(order);
                    ordered = ordered.add(amount)?;
                }
            }
            Err(Error::Invalid(_)) => continue,
            Err(other) => return Err(other),
        }
        step(&mut db, |tx| {
            let now = figures(tx, own)?;
            assert_eq!(now.all()?, ordered, "after {what}: {now:?}");
            if turn % 100 == 0 {
                agrees(tx)?;
            }
            Ok(())
        })?;
    }
    assert!(done.iter().all(|count| *count > 20), "{done:?}");
    close(db)
}
