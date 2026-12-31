//! What happens to an order over the budget, whoever and whatever confirms it.

use crate::setup::*;
use app_account::entry;
use app_job::control::{APPROVE, BLOCK, STANDING, TELL};
use app_job::{MANAGER, OF, OWNER};
use app_purchase::order::steps;
use mbase::Res;
use mkernel::*;
use mui::testing::{Browser, open, user};

/// The outsourcing of the design: a budget of 25,000,000.
fn outsourcing(tx: &mut Tx, how: &str) -> Res<(i64, i64, i64)> {
    let (own, shop) = setup(tx)?;
    let work = service(tx, "제작")?;
    approved(tx, "", &[(own, "25000000")])?;
    rule(tx, how)?;
    Ok((own, shop, work))
}

fn standing(tx: &mut Tx, order: i64) -> Res<String> {
    tx.text(ORDER, order, STANDING)
}

fn overruns(tx: &mut Tx, order: i64) -> Res<Vec<(String, String)>> {
    let mut found = Vec::new();
    for id in tx.page(
        OVERRUN,
        &Query::new(field("order_id").eq(order)).order("id"),
    )? {
        let over = tx.dec(OVERRUN, id, "over")?.to_string();
        found.push((tx.text(OVERRUN, id, "state")?, over));
    }
    Ok(found)
}

fn pair(state: &str, over: &str) -> (String, String) {
    (state.to_string(), over.to_string())
}

#[test]
fn it_is_told_by_default() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let company = tx.company().unwrap();
        assert_eq!(
            tx.text("res.company", company, app_job::control::RULE)?,
            TELL
        );
        let (own, shop, work) = outsourcing(tx, TELL)?;
        let order = buy(tx, shop, own, &[(work, "1", "26000000")])?;
        assert_eq!(standing(tx, order)?, "over");
        assert_eq!(overruns(tx, order)?, vec![pair("noted", "1000000")]);
        assert_eq!(left(tx, own)?, ("25000000".into(), "-1000000".into(), true));
        let id = tx.find(OVERRUN, Domain::All)?.unwrap();
        tx.run_action(OVERRUN, "see", &[id], &Vals::new())?;
        assert_eq!(overruns(tx, order)?, vec![pair("seen", "1000000")]);
        // Less is no news, and more is.
        let line = lines(tx, order)?[0];
        tx.set(LINE, line, "unit_price", dec("25500000"))?;
        Ok(())
    })?;
    step(&mut db, |tx| {
        let order = tx.find(ORDER, Domain::All)?.unwrap();
        assert_eq!(overruns(tx, order)?.len(), 1);
        let line = lines(tx, order)?[0];
        tx.set(LINE, line, "unit_price", dec("27000000"))
    })?;
    step(&mut db, |tx| {
        let order = tx.find(ORDER, Domain::All)?.unwrap();
        let known = vec![pair("seen", "1000000"), pair("noted", "2000000")];
        assert_eq!(overruns(tx, order)?, known);
        steps::cancel(tx, order)?;
        assert_eq!(standing(tx, order)?, "");
        assert_eq!(overruns(tx, order)?[1].0, "dropped");
        Ok(())
    })?;
    close(db)
}

/// By the button, by the function, by the bare state, by an order that is born confirmed, by a line that comes later, by
/// a higher price, and by a line that changes its element.
#[test]
fn no_way_leads_past_a_block() -> Res<()> {
    let mut db = db()?;
    let (own, shop, work, order) = step(&mut db, |tx| {
        let (own, shop, work) = outsourcing(tx, BLOCK)?;
        let order = draft_order(tx, shop, own, &[(work, "1", "26000000")])?;
        Ok((own, shop, work, order))
    })?;
    let check = |result: Res<()>, way: &str| {
        let words = refusal(result);
        assert!(
            words.contains("예산을 넘어 발주할 수 없습니다"),
            "{way}: {words}"
        );
        // Whoever orders is not told how much is left.
        assert!(!words.contains("000"), "{way}: {words}");
    };
    let button = step(&mut db, |tx| {
        tx.run_action(ORDER, "confirm", &[order], &Vals::new())
            .map(|_| ())
    });
    check(button, "button");
    check(
        step(&mut db, |tx| confirm(tx, order).map(|_| ())),
        "function",
    );
    let bare = |tx: &mut Tx| tx.set(ORDER, order, "state", "confirmed");
    check(step(&mut db, bare), "state");
    let born = step(&mut db, |tx| {
        let line = vals! {
            "product_id" => work, "quantity" => 1, "unit_price" => dec("26000000"), OF => own,
        };
        let vals = vals! {
            "partner_id" => shop, "state" => "confirmed", "line_ids" => vec![Cmd::Create(line)],
        };
        tx.create(ORDER, vals).map(|_| ())
    });
    check(born, "born");
    // Exactly as much as there is may be ordered.
    let other = step(&mut db, |tx| {
        assert_eq!(tx.text(ORDER, order, "state")?, "draft");
        let fits = buy(tx, shop, own, &[(work, "1", "25000000")])?;
        assert_eq!(left(tx, own)?, ("25000000".into(), "0".into(), false));
        assert_eq!(overruns(tx, fits)?, vec![]);
        let other = beside(tx, own)?;
        Ok((fits, other))
    })?;
    let (fits, beside) = other;
    let line = step(&mut db, |tx| Ok(lines(tx, fits)?[0]))?;
    let dearer = |tx: &mut Tx| tx.set(LINE, line, "unit_price", dec("25000001"));
    check(step(&mut db, dearer), "price");
    check(
        step(&mut db, |tx| tx.set(LINE, line, "quantity", 2)),
        "quantity",
    );
    let later = |tx: &mut Tx| {
        let vals = vals! {
            "order_id" => fits, "product_id" => work, "quantity" => 1, "unit_price" => 1, OF => own,
        };
        tx.create(LINE, vals).map(|_| ())
    };
    check(step(&mut db, later), "line");
    // The other element has no budget although its project has one, so it may cost nothing.
    check(
        step(&mut db, |tx| tx.set(LINE, line, OF, beside)),
        "element",
    );
    // With a larger budget it goes.
    step(&mut db, |tx| {
        approved(tx, "외주비가 올랐습니다", &[(own, "26000000")])?;
        assert!(confirm(tx, order)?);
        Ok(())
    })?;
    close(db)
}

/// Two orders fit one by one and not together: the second is stopped, in whichever order they come.
#[test]
fn what_is_left_is_given_once() -> Res<()> {
    for turned in [false, true] {
        let mut db = db()?;
        let mut both = step(&mut db, |tx| {
            let (own, shop, work) = outsourcing(tx, BLOCK)?;
            let goods = [(work, "1", "15000000")];
            Ok(vec![
                draft_order(tx, shop, own, &goods)?,
                draft_order(tx, shop, own, &goods)?,
            ])
        })?;
        if turned {
            both.reverse();
        }
        assert!(step(&mut db, |tx| confirm(tx, both[0]))?);
        assert!(step(&mut db, |tx| confirm(tx, both[1])).is_err());
        close(db)?;
    }
    let mut db = db()?;
    let both = step(&mut db, |tx| {
        let (own, shop, work) = outsourcing(tx, BLOCK)?;
        let goods = [(work, "1", "15000000")];
        let one = draft_order(tx, shop, own, &goods)?;
        Ok([one, draft_order(tx, shop, own, &goods)?])
    })?;
    // Nor both at once.
    assert!(
        step(&mut db, |tx| tx.run_action(
            ORDER,
            "confirm",
            &both,
            &Vals::new()
        ))
        .is_err()
    );
    step(&mut db, |tx| {
        assert_eq!(tx.count(ORDER, field("state").eq("confirmed"))?, 0);
        Ok(())
    })?;
    close(db)
}

#[test]
fn an_approval_is_for_one_order_and_one_amount() -> Res<()> {
    let mut db = db()?;
    let ask = |tx: &mut Tx, order: i64| {
        tx.run_action(ORDER, "ask_budget", &[order], &Vals::new())
            .map(|_| ())
    };
    let (own, shop, work, order) = step(&mut db, |tx| {
        let (own, shop, work) = outsourcing(tx, APPROVE)?;
        let order = draft_order(tx, shop, own, &[(work, "1", "26000000")])?;
        Ok((own, shop, work, order))
    })?;
    let words = refusal(step(&mut db, |tx| confirm(tx, order)));
    assert!(words.contains("'예산 승인 부탁'"), "{words}");
    step(&mut db, |tx| ask(tx, order))?;
    // Asking twice leaves one question.
    step(&mut db, |tx| ask(tx, order))?;
    step(&mut db, |tx| {
        let known = vec![pair("dropped", "1000000"), pair("asked", "1000000")];
        assert_eq!(overruns(tx, order)?, known);
        assert_eq!(standing(tx, order)?, "asked");
        Ok(())
    })?;
    assert!(step(&mut db, |tx| confirm(tx, order)).is_err());
    let approve = |tx: &mut Tx| {
        let waiting = tx.search(OVERRUN, field("state").eq("asked"))?;
        tx.run_action(OVERRUN, "approve", &waiting, &Vals::new())
            .map(|_| ())
    };
    step(&mut db, approve)?;
    // The order became dearer after the approval.
    let line = step(&mut db, |tx| Ok(lines(tx, order)?[0]))?;
    step(&mut db, |tx| {
        tx.set(LINE, line, "unit_price", dec("26000001"))
    })?;
    assert!(step(&mut db, |tx| confirm(tx, order)).is_err());
    step(&mut db, |tx| {
        tx.set(LINE, line, "unit_price", dec("26000000"))
    })?;
    // Another order took some of the budget meanwhile.
    let small = step(&mut db, |tx| buy(tx, shop, own, &[(work, "1", "500")]))?;
    assert!(step(&mut db, |tx| confirm(tx, order)).is_err());
    step(&mut db, |tx| steps::cancel(tx, small))?;
    assert!(step(&mut db, |tx| confirm(tx, order))?);
    let words = refusal(step(&mut db, |tx| {
        tx.set(LINE, line, "unit_price", dec("26000001"))
    }));
    assert!(words.contains("새 발주를 만들어"), "{words}");
    // What was approved is gone with the order.
    step(&mut db, |tx| steps::cancel(tx, order))?;
    step(&mut db, |tx| steps::reopen(tx, order))?;
    assert!(step(&mut db, |tx| confirm(tx, order)).is_err());
    step(&mut db, |tx| ask(tx, order))?;
    step(&mut db, |tx| {
        let waiting = tx.search(OVERRUN, field("state").eq("asked"))?;
        let args = vals! { "reason" => "다른 업체에 물으십시오" };
        tx.run_action(OVERRUN, "reject", &waiting, &args)?;
        assert_eq!(standing(tx, order)?, "rejected");
        Ok(())
    })?;
    assert!(step(&mut db, |tx| confirm(tx, order)).is_err());
    close(db)
}

/// An order may need both approvals: that of the purchases for its size, and that of the project for its budget.
#[test]
fn a_large_order_needs_both_approvals() -> Res<()> {
    let app = open(&MODULES)?;
    let buyer = user(&app, "buyer", &[app_purchase::USER])?;
    let head = user(&app, "head", &[app_purchase::MANAGER])?;
    let boss = user(&app, "boss", &[MANAGER])?;
    let order = app.run(&Ctx::system(), |tx| {
        let (own, shop, work) = outsourcing(tx, APPROVE)?;
        let company = tx.company().unwrap();
        tx.set("res.company", company, "purchase_limit", 1_000_000)?;
        draft_order(tx, shop, own, &[(work, "1", "26000000")])
    })?;
    let press = |who: i64, model: &str, name: &str, id: i64| {
        app.run(&Ctx::user(who), |tx| {
            tx.run_action(model, name, &[id], &Vals::new())
        })
    };
    press(buyer, ORDER, "confirm", order)?;
    let words = refusal(press(head, ORDER, "approve", order));
    assert!(words.contains("'예산 승인 부탁'"), "{words}");
    press(head, ORDER, "ask_budget", order)?;
    let id = app.run(&Ctx::system(), |tx| {
        Ok(tx.find(OVERRUN, Domain::All)?.unwrap())
    })?;
    press(boss, OVERRUN, "approve", id)?;
    press(head, ORDER, "approve", order)?;
    app.run(&Ctx::system(), |tx| {
        assert_eq!(tx.text(ORDER, order, "state")?, "confirmed");
        Ok(())
    })
}

/// Everything that counts as a cost takes from the budget, and only an order is stopped by it.
#[test]
fn what_is_kept_and_spent_counts() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let (own, shop) = setup(tx)?;
        let steel = product(tx, "강판", "0")?;
        approved(tx, "", &[(own, "100000")])?;
        rule(tx, BLOCK)?;
        let order = buy(tx, shop, own, &[(steel, "10", "3000")])?;
        receive(tx, order, &["10"])?;
        assert_eq!(told(tx, own)?, ["0", "30000", "0"]);
        assert!(
            tx.attempt(|tx| buy(tx, shop, own, &[(steel, "1", "70001")]))
                .is_err()
        );
        let hand = by_hand(tx, own)?;
        entry::post(tx, &[hand])?;
        assert_eq!(left(tx, own)?, ("100000".into(), "0".into(), false));
        assert!(
            tx.attempt(|tx| buy(tx, shop, own, &[(steel, "1", "1")]))
                .is_err()
        );
        // An expense that is there can't be stopped. It is shown.
        let hand = by_hand(tx, own)?;
        entry::post(tx, &[hand])?;
        assert_eq!(left(tx, own)?, ("100000".into(), "-70000".into(), true));
        Ok(())
    })?;
    close(db)
}

/// Without an approved budget nothing is asked, nor for lines of no project.
#[test]
fn nobody_is_asked_without_a_budget() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let (own, shop) = setup(tx)?;
        let work = service(tx, "제작")?;
        rule(tx, BLOCK)?;
        budget(tx, "", &[(own, "1")])?;
        buy(tx, shop, own, &[(work, "1", "26000000")])?;
        assert_eq!(left(tx, own)?, ("0".into(), "0".into(), false));
        let free = order(tx, shop, &[(work, "1", "26000000")])?;
        assert!(confirm(tx, free)?);
        assert_eq!(tx.count(OVERRUN, Domain::All)?, 0);
        Ok(())
    })?;
    close(db)
}

/// An order from before the budget may still become smaller, and not larger.
#[test]
fn an_old_order_may_shrink() -> Res<()> {
    let mut db = db()?;
    let line = step(&mut db, |tx| {
        let (own, shop) = setup(tx)?;
        let work = service(tx, "제작")?;
        let order = buy(tx, shop, own, &[(work, "10", "100")])?;
        approved(tx, "", &[(own, "500")])?;
        rule(tx, BLOCK)?;
        Ok(lines(tx, order)?[0])
    })?;
    step(&mut db, |tx| tx.set(LINE, line, "quantity", 8))?;
    assert!(step(&mut db, |tx| tx.set(LINE, line, "quantity", 9)).is_err());
    step(&mut db, |tx| tx.set(LINE, line, "quantity", 5))?;
    close(db)
}

/// The buyer learns that it is over the budget, and never a number of it.
#[test]
fn the_buyer_learns_no_amount() -> Res<()> {
    let app = open(&MODULES)?;
    let chief = user(&app, "chief", &[OWNER])?;
    let boss = user(&app, "boss", &[MANAGER])?;
    let buyer = user(&app, "buyer", &[app_purchase::USER])?;
    let order = app.run(&Ctx::system(), |tx| {
        let job = tx.create(JOB, vals! { "name" => "설비 납품", "user_id" => chief })?;
        let own = part(tx, job, "제작")?;
        let shop = vendor(tx, "가온지업")?;
        let work = service(tx, "제작")?;
        approved(tx, "", &[(own, "7654321")])?;
        rule(tx, APPROVE)?;
        draft_order(tx, shop, own, &[(work, "1", "8000000")])
    })?;
    let press = |who: i64, model: &str, name: &str, id: i64| {
        app.run(&Ctx::user(who), |tx| {
            tx.run_action(model, name, &[id], &Vals::new())
        })
    };
    let words = format!("{:?}", press(buyer, ORDER, "confirm", order).err());
    assert!(words.contains("예산을 넘어"), "{words}");
    press(buyer, ORDER, "ask_budget", order)?;
    let id = app.run(&Ctx::system(), |tx| {
        Ok(tx.find(OVERRUN, Domain::All)?.unwrap())
    })?;
    let mut desk = Browser::of(&app, buyer)?;
    for route in [
        format!("form/purchase.order/{order}"),
        "home".to_string(),
        "list/purchase.order".to_string(),
        "list/job.overrun".to_string(),
        "list/job.budget".to_string(),
        format!("form/job.overrun/{id}"),
    ] {
        let _ = desk.visit(&route);
        let page = format!("{:?}", desk.data("main", "")).replace(',', "");
        for amount in ["7654321", "345679"] {
            assert!(!page.contains(amount), "{route}: {page}");
        }
    }
    // The one in charge sees it and doesn't decide it.
    assert!(press(chief, OVERRUN, "approve", id).is_err());
    let mut desk = Browser::of(&app, boss)?;
    desk.visit("home")?;
    let page = format!("{:?}", desk.data("main", "")).replace(',', "");
    assert!(page.contains("345679"), "{page}");
    desk.visit(&format!("form/job.overrun/{id}"))?;
    press(boss, OVERRUN, "approve", id)?;
    press(buyer, ORDER, "confirm", order)?;
    let news = app.run(&Ctx::user(buyer), |tx| Ok(tx.own_news()?.len()))?;
    assert!(news > 0);
    Ok(())
}
