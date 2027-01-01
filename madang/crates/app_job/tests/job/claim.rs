//! What the customer is asked to pay: turn by turn, the down payment in step, and what they hold back.

use crate::setup::*;
use app_account::entry;
use app_job::claim::{self, LINE as PART, MODEL as CLAIM};
use app_job::{OF, OWNER, claim::HELD};
use mbase::{Dec, Res};
use mkernel::*;

const SALE: &str = "sale.order";
const SOLD: &str = "sale.order.line";
const DUE: &str = "account.move.line";

/// A confirmed contract with a line for each amount, each for an element of its own.
fn contract(tx: &mut Tx, held: &str, amounts: &[&str]) -> Res<(i64, i64)> {
    let job = job(tx, "포장 설비")?;
    tx.set(JOB, job, HELD, dec(held))?;
    let order = contract_for(tx, job, amounts)?;
    Ok((job, order))
}

fn contract_for(tx: &mut Tx, job: i64, amounts: &[&str]) -> Res<i64> {
    let customer = vendor(tx, "모의고객")?;
    let work = service(tx, "설비 제작 설치")?;
    let mut lines = Vec::new();
    for amount in amounts {
        let element = part(tx, job, "제작")?;
        lines.push(Cmd::Create(vals! {
            "product_id" => work,
            "quantity" => 1,
            "unit_price" => dec(amount),
            "invoice_rule" => "amount",
            OF => element,
        }));
    }
    let order = tx.create(
        SALE,
        vals! { "partner_id" => customer, "user_id" => None::<i64>, "line_ids" => lines },
    )?;
    app_sale::order::confirm(tx, order)?;
    Ok(order)
}

/// So much of the contract in advance, before taxes.
fn advance(tx: &mut Tx, order: i64, percent: i64) -> Res<i64> {
    let args = vals! { "percent" => percent };
    tx.run_action(SALE, "deposit", &[order], &args)?;
    let made = tx.page(MOVE, &Query::new(Domain::All).order("id desc").page(0, 1))?[0];
    entry::post(tx, &[made])?;
    Ok(made)
}

fn begin(tx: &mut Tx, job: i64, order: i64, percents: &[&str]) -> Res<i64> {
    let made = claim::open(tx, job, order)?;
    let lines = tx.links(CLAIM, made, "line_ids")?;
    for (line, percent) in lines.iter().zip(percents) {
        tx.set(PART, *line, "percent", dec(percent))?;
    }
    Ok(made)
}

/// Claimed, agreed to, invoiced and posted.
fn turn(tx: &mut Tx, job: i64, order: i64, percents: &[&str]) -> Res<(i64, i64)> {
    let made = begin(tx, job, order, percents)?;
    assert!(claim::ask(tx, made)?);
    let invoice = claim::accept(tx, made)?;
    entry::post(tx, &[invoice])?;
    Ok((made, invoice))
}

fn read(tx: &mut Tx, model: &str, id: i64, names: &[&str]) -> Res<Vec<String>> {
    let mut found = Vec::new();
    for name in names {
        found.push(tx.dec(model, id, name)?.to_string());
    }
    Ok(found)
}

fn pay(tx: &mut Tx, invoice: i64, args: &Vals) -> Res<()> {
    tx.run_action(MOVE, "pay", &[invoice], args)?;
    Ok(())
}

const SHOWN: [&str; 7] = [
    "agreed",
    "deducted",
    "held",
    "receivable",
    "tax",
    "payable",
    "percent",
];

#[test]
fn the_example_of_the_plan_comes_out() -> Res<()> {
    let mut db = db()?;
    let (job, order, first, invoice) = step(&mut db, |tx| {
        let (job, order) = contract(tx, "5", &["100000000"])?;
        let paid = advance(tx, order, 20)?;
        pay(tx, paid, &Vals::new())?;
        let first = begin(tx, job, order, &["55"])?;
        let wanted = [
            "55000000", "11000000", "2750000", "41250000", "4400000", "45650000", "55",
        ];
        // The same before there is an invoice and after.
        assert_eq!(read(tx, CLAIM, first, &SHOWN)?, wanted);
        assert!(claim::ask(tx, first)?);
        let invoice = claim::accept(tx, first)?;
        assert_eq!(read(tx, CLAIM, first, &SHOWN)?, wanted);
        entry::post(tx, &[invoice])?;
        assert_eq!(read(tx, CLAIM, first, &SHOWN)?, wanted);
        Ok((job, order, first, invoice))
    })?;
    step(&mut db, |tx| {
        assert_eq!(tx.text(CLAIM, first, "invoice_state")?, "posted");
        assert_eq!(tx.dec(MOVE, invoice, "total")?, dec("48400000"));
        assert_eq!(tx.dec(MOVE, invoice, "held_open")?, dec("2750000"));
        // What the customer pays by default is without what they hold back.
        pay(tx, invoice, &Vals::new())?;
        assert_eq!(tx.dec(MOVE, invoice, "residual")?, dec("2750000"));
        assert_eq!(tx.text(CLAIM, first, "invoice_state")?, "partial");
        assert_eq!(tx.date(MOVE, invoice, "next_due")?, None);
        let (last, rest) = turn(tx, job, order, &["100"])?;
        assert_eq!(
            read(tx, CLAIM, last, &SHOWN)?,
            [
                "45000000", "9000000", "2250000", "33750000", "3600000", "37350000", "100"
            ]
        );
        pay(tx, rest, &Vals::new())?;
        assert_eq!(tx.dec(SALE, order, "deposit_open")?, Dec::ZERO);
        assert_eq!(tx.dec(SALE, order, "invoiced_total")?, dec("110000000"));
        assert_eq!(tx.text(SALE, order, "invoice_state")?, "done");
        // The end of the warranty.
        assert_eq!(claim::release(tx, job, day("2027-12-31"))?, 2);
        for id in [invoice, rest] {
            assert_eq!(tx.date(MOVE, id, "next_due")?, Some(day("2027-12-31")));
            assert_eq!(tx.dec(MOVE, id, "held_open")?, Dec::ZERO);
            pay(tx, id, &Vals::new())?;
            assert_eq!(tx.text(MOVE, id, "payment_state")?, "paid");
        }
        assert_eq!(tx.text(CLAIM, last, "invoice_state")?, "paid");
        let owed = field("account_type")
            .eq("receivable")
            .and(field("is_open").eq(true));
        assert_eq!(tx.count(DUE, owed)?, 0);
        app_sale::check::invariants(tx)
    })?;
    close(db)
}

struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33).checked_rem(limit).unwrap()
    }
}

/// Odd amounts, any number of turns, less agreed to than claimed, invoices cancelled and made anew.
#[test]
fn however_it_is_split_the_whole_is_the_contract() -> Res<()> {
    for seed in 1..=12u64 {
        let mut dice = Dice(seed);
        let mut db = db()?;
        let one = 1_000_003 + dice.below(90_000_000);
        let other = 333 + dice.below(7_000_000);
        let (job, order) = step(&mut db, |tx| {
            let made = contract(tx, "3.33", &[&one.to_string(), &other.to_string()])?;
            if seed % 4 != 0 {
                advance(tx, made.1, 7 + i64::try_from(dice.below(60)).unwrap())?;
            }
            Ok(made)
        })?;
        let mut turns = 0;
        loop {
            let is_done = step(&mut db, |tx| {
                let made = claim::open(tx, job, order)?;
                turns += 1;
                for line in tx.links(CLAIM, made, "line_ids")? {
                    let now = tx.dec(PART, line, "percent")?;
                    let more = Dec::parse(&format!("{}.{:02}", dice.below(30), dice.below(100)))?;
                    let next = if turns > 12 {
                        Dec::from(100)
                    } else {
                        now.add(more)?.min(Dec::from(100))
                    };
                    tx.set(PART, line, "percent", next)?;
                }
                if tx.dec(CLAIM, made, "claimed")?.is_zero() {
                    tx.delete(CLAIM, &[made])?;
                    return Ok(false);
                }
                assert!(claim::ask(tx, made)?);
                if turns <= 12 && dice.below(3) == 0 {
                    let line = tx.links(CLAIM, made, "line_ids")?[0];
                    let less = tx
                        .dec(PART, line, "claimed")?
                        .mul_div(Dec::from(2), Dec::from(3))?;
                    let less = less.round_step(Dec::ONE, mbase::Round::HalfUp)?;
                    if less.is_positive() {
                        tx.set(PART, line, "agreed", less)?;
                    }
                }
                let told = read(tx, CLAIM, made, &SHOWN)?;
                let mut invoice = claim::accept(tx, made)?;
                assert_eq!(read(tx, CLAIM, made, &SHOWN)?, told);
                if dice.below(3) == 0 {
                    tx.run_action(MOVE, "cancel", &[invoice], &Vals::new())?;
                    invoice = claim::bill(tx, made)?;
                    assert_eq!(read(tx, CLAIM, made, &SHOWN)?, told);
                }
                entry::post(tx, &[invoice])?;
                app_sale::check::invariants(tx)?;
                Ok(tx.text(SALE, order, "invoice_state")? == "done")
            })?;
            if is_done {
                break;
            }
            assert!(turns < 40);
        }
        step(&mut db, |tx| {
            let total = tx.dec(SALE, order, "total")?;
            assert_eq!(tx.dec(SALE, order, "invoiced_total")?, total, "{seed}");
            assert_eq!(tx.dec(SALE, order, "deposit_open")?, Dec::ZERO);
            let all = tx.search(CLAIM, field("job_id").eq(job))?;
            let untaxed = Dec::from_int(i64::try_from(one + other).unwrap())?;
            assert_eq!(tx.sum(CLAIM, &all, "agreed")?, untaxed);
            let mut held = Dec::ZERO;
            for id in &all {
                held = held.add(tx.dec(CLAIM, *id, "held")?)?;
            }
            assert_eq!(
                held,
                mcalc::money::percent_of(untaxed, dec("3.33"), Dec::ONE)?
            );
            claim::release(tx, job, day(TODAY))?;
            for id in &all {
                let invoice = tx.link(CLAIM, *id, "invoice_id")?.unwrap();
                if !tx.dec(MOVE, invoice, "residual")?.is_zero() {
                    pay(tx, invoice, &Vals::new())?;
                }
                assert_eq!(tx.dec(MOVE, invoice, "residual")?, Dec::ZERO);
            }
            Ok(())
        })?;
        db.audit()?;
    }
    Ok(())
}

#[test]
fn what_is_not_agreed_to_is_claimed_again() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let (job, order) = contract(tx, "0", &["1000000"])?;
        let first = begin(tx, job, order, &["50"])?;
        assert!(claim::ask(tx, first)?);
        let line = tx.links(CLAIM, first, "line_ids")?[0];
        tx.set(PART, line, "agreed", dec("400000"))?;
        let invoice = claim::accept(tx, first)?;
        assert_eq!(tx.dec(MOVE, invoice, "untaxed")?, dec("400000"));
        let next = begin(tx, job, order, &["50"])?;
        assert_eq!(
            read(tx, CLAIM, next, &["before", "claimed"])?,
            ["400000", "100000"]
        );
        assert!(claim::ask(tx, next)?);
        assert_eq!(tx.int(CLAIM, next, "turn")?, 2);
        Ok(())
    })?;
    close(db)
}

/// The contract grows while the claim is being written.
#[test]
fn a_claim_looks_again_before_it_goes_out() -> Res<()> {
    let mut db = db()?;
    let (order, made) = step(&mut db, |tx| {
        let (job, order) = contract(tx, "0", &["1000000"])?;
        Ok((order, begin(tx, job, order, &["50"])?))
    })?;
    step(&mut db, |tx| {
        let line = tx.links(SALE, order, "line_ids")?[0];
        tx.set(SOLD, line, "unit_price", dec("1200000"))?;
        assert!(!claim::ask(tx, made)?);
        assert_eq!(
            read(tx, CLAIM, made, &["contract", "claimed"])?,
            ["1200000", "600000"]
        );
        Ok(())
    })?;
    assert!(step(&mut db, |tx| claim::ask(tx, made))?);
    close(db)
}

/// What the order says about its invoices, and how much it has to invoice by itself.
fn standing(tx: &mut Tx, order: i64) -> Res<(String, String)> {
    let state = tx.text(SALE, order, "invoice_state")?;
    Ok((state, tx.dec(SALE, order, "to_invoice_total")?.to_string()))
}

/// Only the claims say how much of such a contract is due, so nobody invoices the rest of it from the order.
#[test]
fn a_contract_that_is_claimed_is_not_invoiced_from_the_order() -> Res<()> {
    let mut db = db()?;
    let (job, order, line) = step(&mut db, |tx| {
        let (job, order) = contract(tx, "5", &["1000000"])?;
        Ok((job, order, tx.links(SALE, order, "line_ids")?[0]))
    })?;
    let untouched = |db: &mut Db| -> Res<()> {
        step(db, |tx| {
            assert_eq!(
                standing(tx, order)?,
                ("claims".to_string(), "0".to_string())
            );
            assert!(app_sale::billing::due(tx, order)?.wants.is_empty());
            Ok(())
        })?;
        let row = vals! { "id" => line, "amount" => 1000 };
        let some = vals! { "lines" => vec![Cmd::Create(row)] };
        for (action, args) in [("invoice", Vals::new()), ("invoice_some", some)] {
            let made = step(db, |tx| tx.run_action(SALE, action, &[order], &args));
            assert!(refusal(made).contains("지금 상태에서"), "{action}");
        }
        // Nor by a program that doesn't look at the buttons.
        let bill = app_sale::billing::Bill {
            order,
            wants: vec![(line, dec("1000"))],
            deposits: app_sale::billing::Deposits::AtLast,
            is_claim: false,
        };
        let made = step(db, |tx| app_sale::billing::create(tx, &[bill]));
        assert!(refusal(made).contains("기성으로 청구"));
        Ok(())
    };
    untouched(&mut db)?;
    step(&mut db, |tx| advance(tx, order, 20))?;
    untouched(&mut db)?;
    step(&mut db, |tx| turn(tx, job, order, &["55"]))?;
    untouched(&mut db)?;
    step(&mut db, |tx| {
        turn(tx, job, order, &["100"])?;
        assert_eq!(standing(tx, order)?, ("done".to_string(), "0".to_string()));
        assert_eq!(tx.dec(SALE, order, "deposit_open")?, Dec::ZERO);
        Ok(())
    })?;
    close(db)
}

/// An order may have other lines beside. Those are invoiced from it as ever, without the contract.
#[test]
fn what_is_not_claimed_is_still_invoiced_from_the_order() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let (job, order) = contract(tx, "0", &["1000000"])?;
        let advice = service(tx, "교육")?;
        let vals = vals! {
            "order_id" => order, "product_id" => advice, "quantity" => 2,
            "unit_price" => 50_000, "invoice_rule" => "ordered",
        };
        let other = tx.create(SOLD, vals)?;
        assert_eq!(
            standing(tx, order)?,
            ("due".to_string(), "110000".to_string())
        );
        tx.run_action(SALE, "invoice", &[order], &Vals::new())?;
        assert_eq!(tx.dec(SOLD, other, "invoiced")?, dec("2"));
        assert_eq!(tx.dec(SALE, order, "invoiced_total")?, dec("110000"));
        assert_eq!(standing(tx, order)?.0, "claims");
        turn(tx, job, order, &["100"])?;
        assert_eq!(standing(tx, order)?.0, "done");
        // The same kind of line without a project is nobody's claim.
        let vals = vals! {
            "order_id" => order, "product_id" => advice, "quantity" => 1,
            "unit_price" => 70_000, "invoice_rule" => "amount",
        };
        let free = tx.create(SOLD, vals)?;
        assert_eq!(
            standing(tx, order)?,
            ("due".to_string(), "77000".to_string())
        );
        // It becomes one with the element.
        let element = part(tx, job, "추가")?;
        tx.set(SOLD, free, OF, element)?;
        assert_eq!(standing(tx, order)?.0, "claims");
        tx.set(SOLD, free, OF, None::<i64>)?;
        assert_eq!(standing(tx, order)?.0, "due");
        Ok(())
    })?;
    close(db)
}

/// A line that lowers the price is below zero from the start, and that is no refund. Only if the claims have nothing to
/// ask for any more, the order gives back what was claimed too much.
#[test]
fn what_was_claimed_too_much_goes_back_from_the_order() -> Res<()> {
    let mut db = db()?;
    let (order, line) = step(&mut db, |tx| {
        let (job, order) = contract(tx, "0", &["1000000"])?;
        let cheaper = contract_for(tx, job, &["1000000", "-100000"])?;
        let claims = ("claims".to_string(), "0".to_string());
        assert_eq!(standing(tx, cheaper)?, claims);
        turn(tx, job, order, &["60"])?;
        assert_eq!(standing(tx, order)?, claims);
        Ok((order, tx.links(SALE, order, "line_ids")?[0]))
    })?;
    step(&mut db, |tx| {
        tx.set(SOLD, line, "unit_price", dec("500000"))?;
        assert_eq!(
            standing(tx, order)?,
            ("refund".to_string(), "-110000".to_string())
        );
        tx.run_action(SALE, "invoice", &[order], &Vals::new())?;
        assert_eq!(tx.dec(SALE, order, "invoiced_total")?, dec("550000"));
        assert_eq!(standing(tx, order)?.0, "done");
        Ok(())
    })?;
    // Here the next turn is large enough to bear it.
    let (job, order, line) = step(&mut db, |tx| {
        let job = tx.find(JOB, Domain::All)?.unwrap();
        let order = contract_for(tx, job, &["1000000", "1000000"])?;
        turn(tx, job, order, &["60", "60"])?;
        let line = tx.links(SALE, order, "line_ids")?[0];
        tx.set(SOLD, line, "unit_price", dec("500000"))?;
        assert_eq!(
            standing(tx, order)?,
            ("claims".to_string(), "0".to_string())
        );
        Ok((job, order, line))
    })?;
    step(&mut db, |tx| {
        let (made, _) = turn(tx, job, order, &["100", "100"])?;
        assert_eq!(read(tx, CLAIM, made, &["claimed"])?, ["300000"]);
        assert_eq!(tx.dec(SOLD, line, "open_amount")?, Dec::ZERO);
        assert_eq!(standing(tx, order)?.0, "done");
        Ok(())
    })?;
    close(db)
}

#[test]
fn what_was_asked_or_agreed_to_stays() -> Res<()> {
    let mut db = db()?;
    let (job, order, made) = step(&mut db, |tx| {
        let (job, order) = contract(tx, "5", &["1000000"])?;
        Ok((job, order, begin(tx, job, order, &["30"])?))
    })?;
    // Neither less than before nor more than the contract.
    let line = step(&mut db, |tx| Ok(tx.links(CLAIM, made, "line_ids")?[0]))?;
    let more = step(&mut db, |tx| tx.set(PART, line, "percent", dec("100.01")));
    assert!(refusal(more).contains("이번에 1,000,000까지"));
    let second = step(&mut db, |tx| {
        tx.create(CLAIM, vals! { "job_id" => job, "order_id" => order })
    });
    assert!(refusal(second).contains("아직 송장이 없는"));
    step(&mut db, |tx| claim::ask(tx, made))?;
    for (name, value) in [
        ("percent", "40"),
        ("upto", "400000"),
        ("before", "1"),
        ("contract", "5"),
    ] {
        let changed = step(&mut db, |tx| tx.set(PART, line, name, dec(value)));
        assert!(!refusal(changed).starts_with("not refused"), "{name}");
    }
    assert!(!refusal(step(&mut db, |tx| tx.delete(CLAIM, &[made]))).starts_with("not"));
    assert!(!refusal(step(&mut db, |tx| tx.delete(PART, &[line]))).starts_with("not"));
    let invoice = step(&mut db, |tx| claim::accept(tx, made))?;
    let less = step(&mut db, |tx| tx.set(PART, line, "agreed", dec("1")));
    assert!(refusal(less).contains("인정받은 기성은 고칠 수 없습니다"));
    let rate = step(&mut db, |tx| tx.set(CLAIM, made, HELD, dec("1")));
    assert!(refusal(rate).contains("인정받은 기성은"));
    assert!(!refusal(step(&mut db, |tx| claim::back(tx, made))).starts_with("not"));
    step(&mut db, |tx| entry::post(tx, &[invoice]))?;
    let held = step(&mut db, |tx| tx.set(MOVE, invoice, "held", dec("1")));
    assert!(refusal(held).contains("유보금은 바꿀 수 없습니다"));
    close(db)
}

#[test]
fn a_cancelled_invoice_lets_the_turn_begin_again() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let (job, order) = contract(tx, "5", &["1000000"])?;
        let first = begin(tx, job, order, &["30"])?;
        claim::ask(tx, first)?;
        let invoice = claim::accept(tx, first)?;
        tx.run_action(MOVE, "cancel", &[invoice], &Vals::new())?;
        assert_eq!(tx.text(CLAIM, first, "invoice_state")?, "none");
        claim::back(tx, first)?;
        let line = tx.links(CLAIM, first, "line_ids")?[0];
        tx.set(PART, line, "percent", dec("40"))?;
        claim::ask(tx, first)?;
        assert_eq!(tx.int(CLAIM, first, "turn")?, 1);
        let again = claim::accept(tx, first)?;
        assert_eq!(tx.dec(MOVE, again, "untaxed")?, dec("400000"));
        assert_eq!(tx.dec(MOVE, again, "held")?, dec("20000"));
        Ok(())
    })?;
    close(db)
}

/// Goods go out piece by piece and are invoiced so. Two contracts of one project are claimed apart.
#[test]
fn every_contract_has_its_own_turns() -> Res<()> {
    let mut db = db()?;
    step(&mut db, |tx| {
        let empty = job(tx, "계약 없음")?;
        let none = tx.attempt(|tx| tx.run_action(JOB, "claim", &[empty], &Vals::new()));
        assert!(refusal(none).contains("기성으로 청구할 계약이 없습니다"));
        let (job, one) = contract(tx, "0", &["1000000"])?;
        let other = contract_for(tx, job, &["500000"])?;
        let asked = tx.run_action(JOB, "claim", &[job], &Vals::new())?;
        assert!(matches!(asked, Outcome::Dialog { .. }));
        for order in [one, other] {
            tx.run_action(JOB, "claim", &[job], &vals! { "order" => order })?;
            let made = claim::open(tx, job, order)?;
            assert_eq!(tx.links(CLAIM, made, "line_ids")?.len(), 1);
            let line = tx.links(CLAIM, made, "line_ids")?[0];
            tx.set(PART, line, "percent", dec("10"))?;
            assert!(claim::ask(tx, made)?);
            assert_eq!(tx.int(CLAIM, made, "turn")?, 1);
        }
        let line = tx.links(SALE, one, "line_ids")?[0];
        assert!(tx.link(SOLD, line, OF)?.is_some());
        Ok(())
    })?;
    close(db)
}

#[test]
fn only_who_leads_the_project_sees_and_claims() -> Res<()> {
    let mut db = db()?;
    let (job, order, chief, other, member, clerk) = step(&mut db, |tx| {
        let mut people = Vec::new();
        for (login, group) in [
            ("chief", OWNER),
            ("other", OWNER),
            ("member", app_job::USER),
            ("clerk", app_base::USER),
        ] {
            let group = tx.find("res.groups", field("code").eq(group))?.unwrap();
            people.push(tx.create(
                "res.users",
                vals! { "name" => login, "login" => login, "password" => "x", "group_ids" => vec![group] },
            )?);
        }
        let (job, order) = contract(tx, "5", &["1000000"])?;
        tx.write(
            JOB,
            &[job],
            vals! { "user_id" => people[0], "member_ids" => vec![people[2]] },
        )?;
        let ctx = |place: usize| Ctx::user(people[place]);
        Ok((job, order, ctx(0), ctx(1), ctx(2), ctx(3)))
    })?;
    let made = db.run(&chief, |tx| {
        let Outcome::Open { .. } = tx.run_action(JOB, "claim", &[job], &Vals::new())? else {
            panic!("no claim was opened");
        };
        let made = claim::open(tx, job, order)?;
        let line = tx.links(CLAIM, made, "line_ids")?[0];
        tx.set(PART, line, "percent", dec("40"))?;
        assert_eq!(tx.dec(CLAIM, made, "receivable")?, dec("380000"));
        tx.run_action(CLAIM, "ask", &[made], &Vals::new())?;
        tx.run_action(CLAIM, "accept", &[made], &Vals::new())?;
        assert_eq!(tx.text(CLAIM, made, "invoice_state")?, "draft");
        // They see the contract, and post nothing.
        assert_eq!(tx.search(SALE, Domain::All)?, [order]);
        Ok(made)
    })?;
    for ctx in [&other, &member, &clerk] {
        let seen = db.run(ctx, |tx| Ok(tx.search(CLAIM, Domain::All)?.len()));
        assert_eq!(seen.unwrap_or(0), 0);
        let seen = db.run(ctx, |tx| Ok(tx.search(SALE, Domain::All)?.len()));
        assert_eq!(seen.unwrap_or(0), 0);
        assert!(db.run(ctx, |tx| tx.dec(CLAIM, made, "receivable")).is_err());
        for action in ["claim", "release"] {
            let args = vals! { "date" => day(TODAY) };
            assert!(
                db.run(ctx, |tx| tx.run_action(JOB, action, &[job], &args))
                    .is_err()
            );
        }
        assert!(db.run(ctx, |tx| claim::open(tx, job, order)).is_err());
    }
    assert!(db.run(&member, |tx| tx.dec(JOB, job, HELD)).is_err());
    close(db)
}
