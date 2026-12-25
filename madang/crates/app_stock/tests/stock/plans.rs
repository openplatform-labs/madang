use crate::setup::{
    dec, empty, line, partner, plan_of, planned, product, received, refused, state, step,
};
use app_stock::complete::Rest;
use app_stock::plan::{self, Plan};
use app_stock::transfer::Kind;
use app_stock::{complete, moves, returns};
use mbase::{Dec, Res};
use mkernel::*;

const BY: &str = "order_line_id";

/// An order for some goods, with a line for each of them.
fn order(tx: &mut Tx, wants: &[(i64, &str)]) -> Res<Plan> {
    let mut plan = plan_of(tx, Kind::Out, wants)?;
    for want in &mut plan.wants {
        let line = tx.create("test.line", vals! { "name" => "주문" })?;
        want.set.put(BY, line);
    }
    Ok(plan)
}

fn asked(plan: &Plan, place: usize) -> i64 {
    plan.wants[place].set.link(BY).unwrap_or(0)
}

/// Changes how much the first line wants.
fn change(plan: &Plan, quantity: &str) -> Res<Plan> {
    let mut plan = plan.clone();
    plan.wants[0].quantity = dec(quantity)?;
    Ok(plan)
}

fn open(tx: &mut Tx, line: i64) -> Res<Vec<(String, Dec)>> {
    let own = field(BY)
        .eq(line)
        .and(field("state").is_in(["waiting", "partial", "ready"]));
    let mut open = Vec::new();
    for id in tx.search(moves::MODEL, own)? {
        open.push((
            tx.text(moves::MODEL, id, "transfer_id.name")?,
            tx.dec(moves::MODEL, id, "needed")?,
        ));
    }
    Ok(open)
}

#[test]
fn a_plan_follows_its_order_up_and_down() -> Res<()> {
    let mut db = empty()?;
    let (paper, pen) = step(&mut db, |tx| {
        Ok((product(tx, "종이", "100")?, product(tx, "펜", "10")?))
    })?;
    step(&mut db, |tx| {
        received(tx, &[(paper, "10", "100"), (pen, "50", "10")])
    })?;
    let plan = step(&mut db, |tx| order(tx, &[(paper, "6"), (pen, "20")]))?;
    let transfer = step(&mut db, |tx| plan::cover(tx, &plan, BY))?.unwrap_or(0);
    let first = asked(&plan, 0);
    for quantity in ["6", "8", "8", "3", "12"] {
        let plan = change(&plan, quantity)?;
        step(&mut db, |tx| {
            assert_eq!(
                plan::cover(tx, &plan, BY)?,
                None,
                "no new line for {quantity}"
            );
            let name = tx.label("stock.transfer", transfer)?;
            assert_eq!(open(tx, first)?, [(name, dec(quantity)?)]);
            Ok(())
        })?;
    }
    // Ten of twelve go. What an order wants is what went and what is still to go.
    step(&mut db, |tx| {
        let mut entries = complete::planned(tx, transfer)?;
        entries[0].quantity = dec("10")?;
        let today = tx.today();
        complete::complete_with(tx, transfer, &entries, complete::Rest::Later, today)
    })?;
    step(&mut db, |tx| {
        assert_eq!(plan::done_for(tx, BY, first)?, dec("10")?);
        assert_eq!(open(tx, first)?[0].1, dec("2")?);
        assert_eq!(plan::cover(tx, &change(&plan, "12")?, BY)?, None);
        assert_eq!(open(tx, first)?[0].1, dec("2")?);
        plan::cover(tx, &change(&plan, "15")?, BY)?;
        assert_eq!(open(tx, first)?[0].1, dec("5")?);
        plan::cover(tx, &change(&plan, "10")?, BY)?;
        assert_eq!(open(tx, first)?, []);
        Ok(())
    })?;
    let less = change(&plan, "9")?;
    assert_eq!(
        refused(&mut db, |tx| plan::cover(tx, &less, BY))?,
        "'종이'은(는) 이미 10을(를) 처리해서 그보다 적게 할 수 없습니다. 먼저 반품하십시오."
    );
    // More again makes a new transfer, as all others are finished.
    step(&mut db, |tx| {
        let new = plan::cover(tx, &change(&plan, "11")?, BY)?;
        assert!(new.is_some_and(|new| new != transfer));
        assert_eq!(open(tx, first)?[0].1, Dec::ONE);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn what_came_back_is_not_sent_again() -> Res<()> {
    let mut db = empty()?;
    let paper = step(&mut db, |tx| product(tx, "종이", "100"))?;
    step(&mut db, |tx| received(tx, &[(paper, "10", "100")]))?;
    let plan = step(&mut db, |tx| order(tx, &[(paper, "6")]))?;
    let first = asked(&plan, 0);
    step(&mut db, |tx| {
        let transfer = plan::cover(tx, &plan, BY)?.unwrap_or(0);
        let today = tx.today();
        complete::complete(tx, transfer, today)?;
        let sent = line(tx, transfer)?;
        let back = returns::create(tx, transfer, &[(sent, dec("2")?)])?;
        // The line of the order goes along.
        let returned = line(tx, back)?;
        assert_eq!(tx.link(moves::MODEL, returned, BY)?, Some(first));
        complete::complete(tx, back, today)
    })?;
    step(&mut db, |tx| {
        assert_eq!(plan::done_for(tx, BY, first)?, dec("4")?);
        assert_eq!(plan::cover(tx, &plan, BY)?, None);
        assert_eq!(open(tx, first)?, []);
        // The order may go down to what the customer has kept, and wants more only above what was sent.
        plan::cover(tx, &change(&plan, "4")?, BY)?;
        assert_eq!(open(tx, first)?, []);
        plan::cover(tx, &change(&plan, "7")?, BY)?;
        assert_eq!(open(tx, first)?[0].1, Dec::ONE);
        Ok(())
    })?;
    assert!(refused(&mut db, |tx| plan::cover(tx, &change(&plan, "3")?, BY))?.contains("이미 4"));
    db.audit()
}

/// The customer brings two back, and takes them again after all.
#[test]
fn what_goes_out_once_more_is_with_the_customer() -> Res<()> {
    let mut db = empty()?;
    let paper = step(&mut db, |tx| product(tx, "종이", "100"))?;
    step(&mut db, |tx| received(tx, &[(paper, "10", "100")]))?;
    let plan = step(&mut db, |tx| order(tx, &[(paper, "6")]))?;
    let first = asked(&plan, 0);
    let back = step(&mut db, |tx| {
        let transfer = plan::cover(tx, &plan, BY)?.unwrap_or(0);
        let today = tx.today();
        complete::complete(tx, transfer, today)?;
        let sent = line(tx, transfer)?;
        let back = returns::create(tx, transfer, &[(sent, dec("2")?)])?;
        complete::complete(tx, back, today)?;
        Ok(back)
    })?;
    step(&mut db, |tx| {
        let returned = line(tx, back)?;
        let again = returns::create(tx, back, &[(returned, dec("2")?)])?;
        let today = tx.today();
        complete::complete(tx, again, today)?;
        assert_eq!(plan::done_for(tx, BY, first)?, dec("6")?);
        plan::cover(tx, &change(&plan, "8")?, BY)?;
        assert_eq!(open(tx, first)?[0].1, dec("2")?);
        Ok(())
    })?;
    db.audit()
}

/// What waits to go once more is a part of the order too, so it goes down with it.
#[test]
fn a_second_trip_follows_its_order_down() -> Res<()> {
    let mut db = empty()?;
    let paper = step(&mut db, |tx| product(tx, "종이", "100"))?;
    step(&mut db, |tx| received(tx, &[(paper, "10", "100")]))?;
    let plan = step(&mut db, |tx| order(tx, &[(paper, "6")]))?;
    let first = asked(&plan, 0);
    let again = step(&mut db, |tx| {
        let transfer = plan::cover(tx, &plan, BY)?.unwrap_or(0);
        let today = tx.today();
        complete::complete(tx, transfer, today)?;
        let sent = line(tx, transfer)?;
        let back = returns::create(tx, transfer, &[(sent, dec("3")?)])?;
        complete::complete(tx, back, today)?;
        let returned = line(tx, back)?;
        returns::create(tx, back, &[(returned, dec("3")?)])
    })?;
    // Three are with the customer and three wait. That is all of six, and more is planned anew.
    for (wanted, left) in [("6", "3"), ("5", "2"), ("4", "1")] {
        step(&mut db, |tx| {
            plan::cover(tx, &change(&plan, wanted)?, BY)?;
            let open = open(tx, first)?;
            assert_eq!(open.len(), 1, "{wanted}");
            assert_eq!(open[0].1, dec(left)?, "{wanted}");
            Ok(())
        })?;
    }
    step(&mut db, |tx| {
        plan::cover(tx, &change(&plan, "3")?, BY)?;
        assert_eq!(state(tx, again)?, "cancelled");
        assert_eq!(plan::done_for(tx, BY, first)?, dec("3")?);
        Ok(())
    })?;
    db.audit()
}

/// What the customer has can go back, whatever trip it came with, and nothing else.
#[test]
fn trips_there_and_back_never_bring_more_than_went() -> Res<()> {
    let mut db = empty()?;
    let paper = step(&mut db, |tx| product(tx, "종이", "100"))?;
    step(&mut db, |tx| received(tx, &[(paper, "10", "100")]))?;
    let plan = step(&mut db, |tx| order(tx, &[(paper, "6")]))?;
    let first = asked(&plan, 0);
    let mut trips = step(&mut db, |tx| {
        let transfer = plan::cover(tx, &plan, BY)?.unwrap_or(0);
        let today = tx.today();
        complete::complete(tx, transfer, today)?;
        Ok(vec![(transfer, true)])
    })?;
    let mut with_customer = dec("6")?;
    for (place, quantity) in [
        (0, "2"),
        (0, "3"),
        (1, "1"),
        (2, "3"),
        (3, "1"),
        (4, "2"),
        (0, "1"),
    ] {
        let (from, is_out) = trips[place];
        let quantity = dec(quantity)?;
        let back = step(&mut db, |tx| {
            let sent = line(tx, from)?;
            let most = returns::returnable(tx, sent)?;
            assert!(quantity <= most);
            let more = most.add(Dec::ONE)?;
            let result = tx.attempt(|tx| returns::create(tx, from, &[(sent, more)]));
            assert!(result.is_err());
            let back = returns::create(tx, from, &[(sent, quantity)])?;
            let today = tx.today();
            complete::complete(tx, back, today)?;
            Ok(back)
        })?;
        trips.push((back, !is_out));
        with_customer = if is_out {
            with_customer.sub(quantity)?
        } else {
            with_customer.add(quantity)?
        };
        step(&mut db, |tx| {
            assert_eq!(plan::done_for(tx, BY, first)?, with_customer);
            let mut left = Dec::ZERO;
            for (trip, is_out) in &trips {
                if *is_out {
                    let sent = line(tx, *trip)?;
                    left = left.add(returns::returnable(tx, sent)?)?;
                }
            }
            assert_eq!(left, with_customer);
            Ok(())
        })?;
    }
    db.audit()
}

#[test]
fn not_more_comes_back_than_went() -> Res<()> {
    let mut db = empty()?;
    let paper = step(&mut db, |tx| product(tx, "종이", "100"))?;
    step(&mut db, |tx| received(tx, &[(paper, "10", "100")]))?;
    let back = step(&mut db, |tx| {
        let transfer = planned(tx, Kind::Out, &[(paper, "6")])?;
        let today = tx.today();
        complete::complete(tx, transfer, today)?;
        let sent = line(tx, transfer)?;
        returns::create(tx, transfer, &[(sent, dec("2")?)])
    })?;
    let words = refused(&mut db, |tx| {
        let mut entries = complete::planned(tx, back)?;
        entries[0].quantity = dec("7")?;
        let today = tx.today();
        complete::complete_with(tx, back, &entries, Rest::Later, today)
    })?;
    assert_eq!(
        words,
        "'종이'은(는) 모두 6만 반품할 수 있는데 7이(가) 됩니다."
    );
    db.audit()
}

#[test]
fn cancelling_leaves_what_went() -> Res<()> {
    let mut db = empty()?;
    let (paper, pen) = step(&mut db, |tx| {
        Ok((product(tx, "종이", "100")?, product(tx, "펜", "10")?))
    })?;
    step(&mut db, |tx| {
        received(tx, &[(paper, "4", "100"), (pen, "50", "10")])
    })?;
    let plan = step(&mut db, |tx| order(tx, &[(paper, "6"), (pen, "20")]))?;
    let (first, second) = (asked(&plan, 0), asked(&plan, 1));
    let transfer = step(&mut db, |tx| plan::cover(tx, &plan, BY))?.unwrap_or(0);
    let later = step(&mut db, |tx| {
        let mut entries = complete::planned(tx, transfer)?;
        entries[0].quantity = dec("4")?;
        let today = tx.today();
        complete::complete_with(tx, transfer, &entries, complete::Rest::Later, today)
    })?
    .unwrap_or(0);
    step(&mut db, |tx| {
        assert_eq!(
            tx.link("stock.transfer", later, "backorder_of_id")?,
            Some(transfer)
        );
        plan::cancel_open(tx, BY, &[first, second])?;
        // Again changes nothing.
        plan::cancel_open(tx, BY, &[first, second])?;
        assert_eq!(state(tx, later)?, "cancelled");
        assert_eq!(state(tx, transfer)?, "done");
        assert_eq!(plan::done_for(tx, BY, first)?, dec("4")?);
        assert_eq!(plan::done_for(tx, BY, second)?, dec("20")?);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_plan_keeps_the_unit_of_the_order() -> Res<()> {
    let mut db = empty()?;
    let pencil = step(&mut db, |tx| product(tx, "연필", "10"))?;
    step(&mut db, |tx| received(tx, &[(pencil, "100", "10")]))?;
    let transfer = step(&mut db, |tx| {
        let mut plan = order(tx, &[(pencil, "3")])?;
        plan.partner = Some(partner(tx, "문구점")?);
        plan.wants[0].unit = tx.xid("base.unit/dozen")?;
        let transfer = plan::cover(tx, &plan, BY)?.unwrap_or(0);
        assert_eq!(plan::cover(tx, &plan, BY)?, None);
        Ok(transfer)
    })?;
    step(&mut db, |tx| {
        let id = line(tx, transfer)?;
        assert_eq!(tx.dec(moves::MODEL, id, "quantity")?, dec("3")?);
        assert_eq!(tx.dec(moves::MODEL, id, "needed")?, dec("36")?);
        // Thirty pencils are no whole number of dozens.
        let mut entries = complete::planned(tx, transfer)?;
        entries[0].quantity = dec("6")?;
        let today = tx.today();
        let later = complete::complete_with(tx, transfer, &entries, complete::Rest::Later, today)?;
        let rest = line(tx, later.unwrap_or(0))?;
        assert_eq!(tx.dec(moves::MODEL, rest, "needed")?, dec("30")?);
        assert_eq!(state(tx, later.unwrap_or(0))?, "ready");
        assert_eq!(
            tx.text("stock.transfer", transfer, "partner_id.name")?,
            "문구점"
        );
        Ok(())
    })?;
    db.audit()
}

#[test]
fn services_and_goods_that_nobody_counts() -> Res<()> {
    let mut db = empty()?;
    let (advice, string, paper) = step(&mut db, |tx| {
        let advice = tx.create(
            "product.product",
            vals! { "name" => "상담", "type" => "service" },
        )?;
        let vals = vals! { "name" => "끈", "is_stocked" => false };
        Ok((
            advice,
            tx.create("product.product", vals)?,
            product(tx, "종이", "5")?,
        ))
    })?;
    step(&mut db, |tx| {
        let plan = plan_of(tx, Kind::Out, &[(advice, "1")])?;
        assert_eq!(plan::create(tx, &plan)?, None);
        let plan = plan_of(tx, Kind::Out, &[(advice, "1"), (string, "3"), (paper, "0")])?;
        let transfer = plan::create(tx, &plan)?.unwrap_or(0);
        assert_eq!(tx.links("stock.transfer", transfer, "move_ids")?.len(), 1);
        // Nobody knows how much string there is, so there is always enough.
        assert_eq!(state(tx, transfer)?, "ready");
        let today = tx.today();
        complete::complete(tx, transfer, today)?;
        assert_eq!(tx.count("stock.quant", Domain::All)?, 0);
        assert_eq!(tx.count("stock.value", Domain::All)?, 0);
        Ok(())
    })?;
    db.audit()
}
