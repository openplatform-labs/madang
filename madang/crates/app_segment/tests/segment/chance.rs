//! Many things that happen in no order.

use crate::owner::{keeps_to, login};
use crate::setup::*;
use app_account::entry;
use app_segment::shift::shift;
use app_stock::{count, returns, value};

const KINDS: usize = 13;
const SHIFT: usize = 11;

fn none<T>() -> Res<T> {
    Err(Error::Invalid("none".into()))
}

/// Selling, buying, ways back, refunds, dollars, counts, projects, reversals, moves and new settings by chance. The
/// segments together are always the company, and the income of a delivery is where its cost is. A company that refuses
/// what has no segment refuses only what somebody writes.
fn run(mut seed: u64, turns: usize, shifts: bool, blocks: bool) -> Res<[usize; KINDS]> {
    let (mut db, views) = db()?;
    let mut dice = move |sides: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 33) as usize).checked_rem(sides).unwrap()
    };
    let (firm, goods, parts, job, dollars, people, [lead, above]) = step(&mut db, |tx| {
        let firm = firm(tx)?;
        let other = apart(tx, "기타")?;
        let tape = product(tx, "테이프", "0")?;
        tx.set("product.product", tape, "category_id", other)?;
        let maker = person(tx, "설비담당", "machines", Some(firm.machines))?;
        let clerk = person(tx, "회계담당", "books", None)?;
        let (job, own) = project(tx, Some(firm.machines), maker)?;
        let bare = tx.create(JOB, vals! { "name" => "부문 없음", "user_id" => maker })?;
        let bare = tx.create("job.element", vals! { "name" => "작업", "job_id" => bare })?;
        let dollar = rate(tx, "USD", "2026-12-01", "1300")?;
        rate(tx, "USD", TODAY, "1330")?;
        let list = vals! { "name" => "달러", "currency_id" => dollar };
        let list = tx.create("product.pricelist", list)?;
        let start = ordered(
            tx,
            firm.shop,
            &[(firm.bolt, "50", "900"), (tape, "50", "700")],
        )?;
        receive(tx, start, &["50", "50"])?;
        let goods = [firm.bolt, tape, firm.work];
        if blocks {
            crate::block::block(tx)?;
        }
        // In charge of the machines, and of what is common while it stands below another of theirs.
        let lead = login(tx, "lead", &[app_segment::OWNER])?;
        let above = segment(tx, "지원")?;
        tx.write(
            SEGMENT,
            &[firm.machines, above],
            vals! { "user_id" => lead },
        )?;
        Ok((
            firm,
            goods,
            [own, bare],
            job,
            list,
            [maker, clerk],
            [lead, above],
        ))
    })?;
    let segments = [firm.machines, firm.parts, firm.common];
    let mut done = [0usize; KINDS];
    let mut refused = 0usize;
    for turn in 0..turns {
        let what = dice(KINDS);
        if what == SHIFT && !shifts {
            continue;
        }
        let count_of = dice(6).saturating_add(1);
        let (a, b, c, d) = (dice(1000), dice(1000), dice(1000), dice(1000));
        let pick = |ids: &[i64], by: usize| match by.checked_rem(ids.len()) {
            None => none(),
            Some(place) => Ok(ids[place]),
        };
        let ctx = match dice(3) {
            0 => Ctx::system(),
            _ => Ctx::user(people[dice(2)]),
        };
        let work = |tx: &mut Tx| {
            let today = tx.today();
            match what {
                0 => {
                    let price = b.saturating_add(500).to_string();
                    let size = count_of.to_string();
                    let made = order(tx, firm.shop, &[(goods[a % 3], &size, &price)])?;
                    let line = lines(tx, made)?[0];
                    if c % 3 == 0 {
                        tx.set(LINE, line, app_job::OF, parts[d % 2])?;
                    } else if c % 3 == 1 {
                        tx.set(LINE, line, OF, segments[d % 3])?;
                    }
                    confirm(tx, made)?;
                }
                1 => {
                    let open = field("purchase_id").is_set().and(field("state").ne("done"));
                    let open = tx.search(TRANSFER, open)?;
                    let order = pick(&open, a)?;
                    let Some(order) = tx.link(TRANSFER, order, "purchase_id")? else {
                        return none();
                    };
                    receive(
                        tx,
                        order,
                        &[&count_of.min((b % 3).saturating_add(1)).to_string()],
                    )?;
                }
                2 => {
                    let open = tx.search(ORDER, field("state").eq("confirmed"))?;
                    let made = bill(tx, pick(&open, a)?)?;
                    // Another price than what was ordered leaves a gap.
                    if b % 2 == 0 {
                        let item = tx.links(MOVE, made, "item_ids")?[0];
                        tx.set(
                            ITEM,
                            item,
                            "unit_price",
                            dec(&c.saturating_add(500).to_string()),
                        )?;
                    }
                    entry::post(tx, &[made])?;
                }
                3 => {
                    let mut line = vals! {
                        "product_id" => goods[a % 3], "quantity" => count_of as i64,
                        "unit_price" => b.saturating_add(1000) as i64,
                    };
                    let mut head = vals! { "partner_id" => firm.customer };
                    if c % 4 == 0 {
                        line.put(app_job::OF, parts[d % 2]);
                    } else if c % 4 == 1 {
                        line.put(OF, segments[d % 3]);
                    } else if c % 4 == 2 {
                        head.put("pricelist_id", dollars);
                        line.put("unit_price", (b % 9).saturating_add(1) as i64);
                    }
                    sale(tx, head, line)?;
                }
                4 => {
                    let open = field("sale_id").is_set().and(field("state").ne("done"));
                    let open = tx.search(TRANSFER, open)?;
                    finish(tx, pick(&open, a)?)?;
                }
                5 => {
                    let open = tx.search("sale.order", field("state").eq("confirmed"))?;
                    let made = invoice(tx, pick(&open, a)?)?;
                    entry::post(tx, &[made])?;
                }
                6 => {
                    let own = field("state").eq("posted");
                    let own = own.and(field("kind").is_in(["sale_invoice", "purchase_bill"]));
                    let own = pick(&tx.search(MOVE, own)?, a)?;
                    let action = if b % 2 == 0 { "reverse" } else { "pay" };
                    tx.run_action(MOVE, action, &[own], &vals! { "date" => day(TODAY) })?;
                }
                7 => {
                    let went = field("state")
                        .eq("done")
                        .and(field("return_of_id").is_empty());
                    let went = pick(&tx.search(STOCK_MOVE, went)?, a)?;
                    let Some(transfer) = tx.link(STOCK_MOVE, went, "transfer_id")? else {
                        return none();
                    };
                    let back = returns::create(tx, transfer, &[(went, dec("1"))])?;
                    finish(tx, back)?;
                }
                8 => {
                    let product = goods[a % 2];
                    if b % 2 == 0 {
                        let cost = dec(&c.saturating_add(600).to_string());
                        value::revalue(tx, product, cost, today, "조정")?;
                    } else {
                        let place = field("usage").eq("internal");
                        let place = match tx.registry().field("stock.location", "usage") {
                            Ok(_) => place,
                            Err(_) => field("kind").eq("internal"),
                        };
                        let place = pick(&tx.search("stock.location", place)?, d)?;
                        let vals = vals! { "location_id" => place, "product_id" => product };
                        let made = tx.create("stock.count", vals)?;
                        count::enter(tx, made, dec(&(c % 60).to_string()))?;
                        count::post(tx, made, today)?;
                    }
                }
                9 => {
                    let out = to_site(tx, parts[a % 2], goods[b % 2], &count_of.to_string())?;
                    finish(tx, out)?;
                }
                10 => {
                    let own = (b % 2 == 0).then(|| segments[c % 3]);
                    let code = ["6010", "6100"][d % 2];
                    let made = cost(tx, code, a.saturating_add(100) as i64, own, TODAY)?;
                    entry::post(tx, &[made])?;
                    if a % 4 == 0 {
                        tx.run_action(MOVE, "reverse", &[made], &vals! { "date" => day(TODAY) })?;
                    } else if a % 4 == 1 {
                        tx.run_action(MOVE, "reset", &[made], &Vals::new())?;
                    }
                }
                SHIFT => {
                    let own = field("state").eq("posted");
                    let own = own.and(field("account_type").is_in(RESULT));
                    let own = pick(&tx.search(ITEM, own)?, a)?;
                    let made = shift(tx, &[own], segments[b % 3], today, "잘못 적음")?;
                    if c % 3 == 0 {
                        let args = vals! { "date" => day(TODAY) };
                        tx.run_action(MOVE, "reverse", &made, &args)?;
                    }
                }
                _ => match a % 3 {
                    0 => tx.set(JOB, job, OF, segments[b % 3])?,
                    1 => {
                        let all = tx.search(FIRST, Domain::All)?;
                        tx.set(FIRST, pick(&all, c)?, OF, segments[b % 3])?;
                    }
                    _ => {
                        let common = Some(segments[b % 3]);
                        begin(tx, "2026-12-01", common)?;
                    }
                },
            }
            Ok(())
        };
        // Writes what people may not, as the connections between the modules do, but in the name of this person.
        match db.run(&ctx, |tx| tx.sudo(work)) {
            Ok(()) => done[what] = done[what].saturating_add(1),
            Err(Error::Invalid(text)) => {
                // Only a move may be refused for its segment, and what people write where the company wants it so.
                // Nothing of the rest of the daily work is.
                let is_asked = blocks && [2, 5, 10].contains(&what);
                let is_missing = text.contains("줄에 '부문'이 없습니다");
                assert!(
                    what == SHIFT || !text.contains("부문") || is_asked && is_missing,
                    "{what}: {text}"
                );
                refused = refused.saturating_add(usize::from(is_missing));
                continue;
            }
            Err(other) => return Err(other),
        }
        if turn % 10 == 0 {
            step(&mut db, |tx| {
                let below = [None, Some(above)][turn.wrapping_div(10) % 2];
                tx.set(SEGMENT, firm.common, "parent_id", below)?;
                agrees(tx, &views)
            })?;
            keeps_to(&mut db, &views, lead)?;
        }
        if turn % 100 == 0 {
            step(&mut db, |tx| {
                crate::income::check(tx, &views, "2026-12-01", "2026-12-31")
            })?;
        }
    }
    step(&mut db, |tx| {
        agrees(tx, &views)?;
        crate::income::check(tx, &views, "2026-12-01", "2026-12-31")?;
        if !shifts {
            let pairs = goes_together(tx)?;
            assert!(pairs > 50, "{pairs}");
        }
        app_stock::check::invariants(tx)
    })?;
    assert_eq!(refused > 0, blocks, "{refused}");
    db.audit()?;
    Ok(done)
}

#[test]
fn the_segments_are_the_company_by_chance() -> Res<()> {
    let done = run(20_270_102, 1200, true, false)?;
    assert!(done.iter().all(|count| *count > 10), "{done:?}");
    Ok(())
}

#[test]
fn income_and_cost_stay_together_by_chance() -> Res<()> {
    run(20_270_103, 1200, false, false)?;
    Ok(())
}

#[test]
fn goods_and_money_never_wait_for_a_segment_by_chance() -> Res<()> {
    let done = run(20_270_104, 1200, true, true)?;
    assert!(done.iter().all(|count| *count > 5), "{done:?}");
    Ok(())
}

fn seeds(from: u64) -> Res<()> {
    for seed in from..from.saturating_add(5) {
        let done = run(seed, 1200, seed % 2 == 0, seed % 4 > 1)?;
        println!("{seed}: {done:?}");
    }
    Ok(())
}

#[test]
#[ignore = "many seeds, for a change of the rules"]
fn many_seeds() -> Res<()> {
    seeds(1)
}

#[test]
#[ignore = "many seeds, for a change of the rules"]
fn more_seeds() -> Res<()> {
    seeds(6)
}

#[test]
#[ignore = "many seeds, for a change of the rules"]
fn still_more_seeds() -> Res<()> {
    seeds(11)
}

#[test]
#[ignore = "many seeds, for a change of the rules"]
fn the_last_seeds() -> Res<()> {
    seeds(16)
}
