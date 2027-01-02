//! Many things that happen in no order.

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
/// segments together are always the company, and the income of a delivery is where its cost is.
fn run(mut seed: u64, turns: usize, shifts: bool) -> Res<[usize; KINDS]> {
    let (mut db, views) = db()?;
    let mut dice = move |sides: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 33) as usize).checked_rem(sides).unwrap()
    };
    let (firm, goods, parts, job, dollars, people) = step(&mut db, |tx| {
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
        Ok((firm, goods, [own, bare], job, list, [maker, clerk]))
    })?;
    let segments = [firm.machines, firm.parts, firm.common];
    let mut done = [0usize; KINDS];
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
                // Only a move may be refused for its segment. Nothing of the daily work is.
                assert!(what == SHIFT || !text.contains("부문"), "{what}: {text}");
                continue;
            }
            Err(other) => return Err(other),
        }
        if turn % 10 == 0 {
            step(&mut db, |tx| agrees(tx, &views))?;
        }
    }
    step(&mut db, |tx| {
        agrees(tx, &views)?;
        if !shifts {
            let pairs = goes_together(tx)?;
            assert!(pairs > 50, "{pairs}");
        }
        app_stock::check::invariants(tx)
    })?;
    db.audit()?;
    Ok(done)
}

#[test]
fn the_segments_are_the_company_by_chance() -> Res<()> {
    let done = run(20_270_102, 1200, true)?;
    assert!(done.iter().all(|count| *count > 10), "{done:?}");
    Ok(())
}

#[test]
fn income_and_cost_stay_together_by_chance() -> Res<()> {
    run(20_270_103, 1200, false)?;
    Ok(())
}

#[test]
#[ignore = "many seeds, for a change of the rules"]
fn many_seeds() -> Res<()> {
    for seed in 1..=20 {
        let done = run(seed, 1200, seed % 2 == 0)?;
        println!("{seed}: {done:?}");
    }
    Ok(())
}
