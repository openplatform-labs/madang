//! Who is in charge of a segment sees its result and nobody else's: not in a list, a sum, a search, a field of whatever
//! they may read, or on a screen.

use crate::income::{KEY, amount, behind, figure, labels, name, report};
use crate::setup::*;
use app_account::{READER, entry};
use app_segment::OWNER;
use app_segment::shift::shift;
use mui::Views;
use mui::testing::{Browser, open};
use std::collections::BTreeSet;

pub fn login(tx: &mut Tx, name: &str, groups: &[&str]) -> Res<i64> {
    let vals = vals! { "name" => name, "login" => name, "password" => "x" };
    let id = tx.create("res.users", vals)?;
    app_base::user::add_groups(tx, id, groups)?;
    Ok(id)
}

struct Trade {
    firm: Firm,
    /// In charge of the machines.
    lead: i64,
    /// In the group, and in charge of nothing.
    idle: i64,
    reader: i64,
}

/// Each document has a line of the machines and one of the parts, so that the two stand as close as they can.
fn trade(tx: &mut Tx) -> Res<Trade> {
    let firm = firm(tx)?;
    let lead = login(tx, "lead", &[OWNER])?;
    let idle = login(tx, "idle", &[OWNER])?;
    let reader = login(tx, "reader", &[READER])?;
    tx.set(SEGMENT, firm.machines, "user_id", lead)?;
    tx.set(SEGMENT, firm.parts, "user_id", reader)?;
    let services = tx.xid("base.category/service")?;
    first(tx, "category", services, firm.machines)?;
    let goods = [(firm.bolt, "3", "1765432"), (firm.work, "1", "21000")];
    let bought = ordered(tx, firm.shop, &goods)?;
    receive(tx, bought, &["3"])?;
    let billed = bill(tx, bought)?;
    entry::post(tx, &[billed])?;
    let rows = [(firm.bolt, 2, 2_876_543), (firm.work, 1, 34_000)];
    let rows = rows.map(|(product, quantity, price)| {
        Cmd::Create(
            vals! { "product_id" => product, "quantity" => quantity, "unit_price" => price },
        )
    });
    let seller = tx.find("res.users", field("login").eq("seller"))?;
    let head = vals! {
        "partner_id" => firm.customer, "user_id" => seller, "line_ids" => rows.to_vec(),
    };
    let order = tx.create(app_sale::order::MODEL, head)?;
    app_sale::order::confirm(tx, order)?;
    deliver(tx, order)?;
    let sold = invoice(tx, order)?;
    entry::post(tx, &[sold])?;
    for (amount, own) in [
        (5_000, Some(firm.machines)),
        (7_654_321, Some(firm.parts)),
        (4_321_987, Some(firm.common)),
        (3_219_876, None),
    ] {
        let made = cost(tx, "6010", amount, own, TODAY)?;
        entry::post(tx, &[made])?;
    }
    // Written for the machines, and not posted.
    cost(tx, "6010", 6_543_219, Some(firm.machines), TODAY)?;
    Ok(Trade {
        firm,
        lead,
        idle,
        reader,
    })
}

/// What the lead may not hear: all amounts of the books but those of their own lines.
fn secrets(tx: &mut Tx, own: i64) -> Res<BTreeSet<Dec>> {
    let mut found = BTreeSet::new();
    let mine = field(OF).eq(own).and(field("state").eq("posted"));
    let mine = mine.and(field("account_type").is_in(RESULT));
    for id in tx.search(ITEM, mine.clone().negate())? {
        found.insert(tx.dec(ITEM, id, "balance")?.abs()?);
    }
    for id in tx.search(MOVE, Domain::All)? {
        for path in ["untaxed", "tax", "total", "book_total"] {
            found.insert(tx.dec(MOVE, id, path)?.abs()?);
        }
    }
    for id in tx.search(ITEM, mine)? {
        found.remove(&tx.dec(ITEM, id, "balance")?.abs()?);
    }
    // Small ones are also quantities and numbers.
    found.retain(|amount| *amount > Dec::from(1_000));
    Ok(found)
}

#[test]
fn they_see_the_lines_of_their_own_and_below() -> Res<()> {
    let (mut db, _) = db()?;
    let trade = step(&mut db, trade)?;
    let (machines, parts) = (trade.firm.machines, trade.firm.parts);
    let seen = |db: &mut Db, user: i64| {
        db.run(&Ctx::user(user), |tx| {
            let mut found = BTreeSet::new();
            for id in tx.search(ITEM, Domain::All)? {
                if user != trade.reader {
                    assert_eq!(tx.text(ITEM, id, "state")?, "posted");
                }
                found.insert(tx.link(ITEM, id, OF)?);
            }
            Ok(found)
        })
    };
    assert_eq!(seen(&mut db, trade.lead)?, BTreeSet::from([Some(machines)]));
    assert!(seen(&mut db, trade.idle)?.is_empty());
    assert!(seen(&mut db, trade.reader)?.contains(&None));
    // Without the group, being in charge is only a name.
    step(&mut db, |tx| {
        let plain = login(tx, "plain", &[app_base::USER])?;
        tx.set(SEGMENT, machines, "user_id", plain)?;
        assert!(!tx.search(ITEM, field(OF).eq(machines))?.is_empty());
        Ok(())
    })?;
    assert!(seen(&mut db, trade.lead)?.is_empty());
    // One above both, and one of another company.
    step(&mut db, |tx| {
        let company = tx.xid("base.company")?;
        let vals = vals! { "name" => "전체", "company_id" => company, "user_id" => trade.idle };
        let above = tx.create(SEGMENT, vals)?;
        tx.write(SEGMENT, &[machines, parts], vals! { "parent_id" => above })?;
        let vals = vals! { "name" => "위", "company_id" => company, "user_id" => trade.lead };
        let top = tx.create(SEGMENT, vals)?;
        tx.set(SEGMENT, above, "parent_id", top)
    })?;
    let both = BTreeSet::from([Some(machines), Some(parts)]);
    assert_eq!(seen(&mut db, trade.idle)?, both);
    assert_eq!(seen(&mut db, trade.lead)?, both);
    step(&mut db, |tx| {
        let above = tx.find(SEGMENT, field("name").eq("전체"))?.unwrap();
        tx.set(SEGMENT, above, "parent_id", None::<i64>)
    })?;
    assert!(seen(&mut db, trade.lead)?.is_empty());
    assert_eq!(seen(&mut db, trade.idle)?, both);
    db.audit()
}

#[test]
fn another_company_stays_shut() -> Res<()> {
    let (mut db, _) = db()?;
    let trade = step(&mut db, trade)?;
    let there = step(&mut db, |tx| {
        let company = tx.create("res.company", vals! { "name" => "다른 회사" })?;
        let vals = vals! { "name" => "설비", "company_id" => company, "user_id" => trade.lead };
        tx.create(SEGMENT, vals)
    })?;
    let lead = Ctx::user(trade.lead);
    db.run(&lead, |tx| {
        assert!(tx.search(SEGMENT, field("id").eq(there))?.is_empty());
        Ok(())
    })?;
    let (registry, views) = mui::declare(&MODULES)?;
    drop(registry);
    let refused = db.run(&lead, |tx| {
        report(tx, &views.office, KEY, days().set("segment", there))
    });
    assert!(refused.is_err());
    Ok(())
}

/// Whatever has happened: the lines and the report of somebody in charge are those of their segments.
pub fn keeps_to(db: &mut Db, views: &Views, lead: i64) -> Res<()> {
    let wanted = step(db, |tx| {
        let own = tx.search(SEGMENT, field("owner_ids").eq(lead))?;
        let own = field(OF).is_in(own).and(field("state").eq("posted"));
        tx.search(ITEM, own.and(field("account_type").is_in(RESULT)))
    })?;
    let total = step(db, |tx| tx.sum(ITEM, &wanted, "balance"))?;
    db.run(&Ctx::user(lead), |tx| {
        assert_eq!(tx.search(ITEM, Domain::All)?, wanted);
        let own = report(tx, views, KEY, days().set("compare", "months"))?;
        assert_eq!(figure(&own, "순이익", "2026년 12월"), total.neg()?);
        Ok(())
    })
}

fn days() -> Vals {
    vals! { "since" => day("2026-12-01"), "until" => day("2026-12-31"), "compare" => "segments" }
}

/// Goes through every field of every record that the lead may read.
#[test]
fn no_field_tells_an_amount_of_others() -> Res<()> {
    let (mut db, _) = db()?;
    let trade = step(&mut db, trade)?;
    // A line that was moved away leads to the one that has it now.
    step(&mut db, |tx| {
        let own = field(OF).eq(trade.firm.parts).and(field("debit").gt(0));
        let line = tx.search(ITEM, own.and(field("account_id.code").eq("6010")))?;
        shift(tx, &line, trade.firm.common, day(TODAY), "잘못 적음")?;
        let made = cost(tx, "6010", 8_000, Some(trade.firm.machines), TODAY)?;
        entry::post(tx, &[made])?;
        let line = counted(tx, made)?;
        shift(tx, &line, trade.firm.common, day(TODAY), "잘못 적음")?;
        Ok(())
    })?;
    let secrets = step(&mut db, |tx| secrets(tx, trade.firm.machines))?;
    assert!(secrets.len() > 12, "{secrets:?}");
    let models: Vec<(String, Vec<String>)> = step(&mut db, |tx| {
        let mut found = Vec::new();
        for model in tx.registry().models() {
            let fields = tx.registry().fields(&model.name)?;
            let fields = fields.iter().map(|own| own.name.clone()).collect();
            found.push((model.name.clone(), fields));
        }
        Ok(found)
    })?;
    // With the prices of purchases, which others may have given them, there is more to read, and still not this.
    let mut heard = |user: i64| -> Res<(usize, Vec<String>)> {
        let (mut count, mut told) = (0, Vec::new());
        for (model, fields) in &models {
            db.run(&Ctx::user(user), |tx| {
                let Ok(ids) = tx.search(model, Domain::All) else {
                    return Ok(());
                };
                for id in ids {
                    for name in fields {
                        let Ok(value) = tx.get(model, id, name) else {
                            continue;
                        };
                        count += 1;
                        let is_told = match &value {
                            Value::Dec(amount) => secrets.contains(&amount.abs()?),
                            Value::Text(text) => {
                                let text = text.replace(',', "");
                                secrets.iter().any(|own| text.contains(&own.to_string()))
                            }
                            _ => false,
                        };
                        if is_told {
                            told.push(format!("{model} {id} {name}: {value:?}"));
                        }
                    }
                }
                Ok(())
            })?;
        }
        Ok((count, told))
    };
    let (count, told) = heard(trade.lead)?;
    assert!(count > 1_000 && told.is_empty(), "{count} {told:?}");
    // The same way through does find them for whoever reads the books.
    let (_, told) = heard(trade.reader)?;
    assert!(told.len() > 50, "{}", told.len());
    Ok(())
}

/// Neither by a path from one's own line, nor by a sum, nor by asking for those above an amount.
#[test]
fn no_way_leads_around() -> Res<()> {
    let (mut db, _) = db()?;
    let trade = step(&mut db, trade)?;
    let (foreign, entry) = step(&mut db, |tx| {
        let own = field(OF)
            .eq(trade.firm.parts)
            .and(field("item_of").is_set());
        let line = tx.find(ITEM, own)?.unwrap();
        Ok((line, tx.link(ITEM, line, "move_id")?.unwrap()))
    })?;
    db.run(&Ctx::user(trade.lead), |tx| {
        let mine = tx.search(ITEM, field("move_id").eq(entry))?;
        assert_eq!(mine.len(), 1);
        for path in ["balance", "what", "label"] {
            assert!(tx.attempt(|tx| tx.get(ITEM, foreign, path)).is_err());
        }
        assert!(
            tx.attempt(|tx| tx.sum(ITEM, &[foreign], "balance"))
                .is_err()
        );
        // The entry itself is out of reach, so a question about it finds nothing and sorts nothing.
        let all = tx.search(ITEM, Domain::All)?;
        assert_eq!(all.len(), 3);
        for path in ["move_id.total", "move_id.untaxed"] {
            assert!(tx.attempt(|tx| tx.get(ITEM, mine[0], path)).is_err());
            // The kernel takes what is out of reach for empty, which is zero here, whatever the entries come to.
            for limit in [-1, 0, 1, 10_000, 1_000_000, 100_000_000] {
                let is_below_zero = limit < 0;
                for (asked, all_of_them) in [
                    (field(path).gt(limit), is_below_zero),
                    (field(path).le(limit), !is_below_zero),
                    (field("move_id").any(field("total").gt(limit)), false),
                    (field("move_id").none(field("total").gt(limit)), true),
                ] {
                    let wanted = if all_of_them { all.len() } else { 0 };
                    assert_eq!(tx.search(ITEM, asked)?.len(), wanted, "{path} {limit}");
                }
            }
            let mut sorted = Vec::new();
            for way in ["", " desc"] {
                let order = Query::new(Domain::All).order(&format!("{path}{way}, id"));
                sorted.push(tx.attempt(|tx| tx.page(ITEM, &order)).ok());
            }
            assert_eq!(sorted[0], sorted[1], "{path}");
        }
        // Lines behind a relation are only those that one may read.
        for path in ["move_id.line_ids.balance", "account_id.code"] {
            let asked = tx.attempt(|tx| {
                tx.search(ITEM, field(path).is_set())
                    .map(|found| found.len())
            });
            let all = tx.count(ITEM, Domain::All)?;
            assert!(asked.as_ref().map_or(true, |count| *count <= all));
        }
        let asked = field("user_id.name").is_set();
        assert!(!tx.search(SEGMENT, asked)?.is_empty());
        for group in tx.group(ITEM, Domain::All, &[OF], &["debit", "credit"])? {
            assert_eq!(group.keys[0], Value::Ref(trade.firm.machines));
        }
        for (model, id) in [(MOVE, entry), (ITEM, mine[0])] {
            assert!(tx.attempt(|tx| tx.set(model, id, "name", "x")).is_err());
        }
        let args = vals! {
            "segment" => trade.firm.common, "date" => day(TODAY), "reason" => "내 것이 아님",
        };
        let moved = tx.attempt(|tx| tx.run_action(ITEM, "move_segment", &mine, &args));
        assert!(moved.is_err());
        let me = tx.uid();
        let taken = tx.attempt(|tx| tx.set(SEGMENT, trade.firm.parts, "user_id", me));
        assert!(taken.is_err());
        Ok(())
    })
}

#[test]
fn the_report_has_their_columns_and_no_others() -> Res<()> {
    let (mut db, views) = db()?;
    let trade = step(&mut db, trade)?;
    let (machines, parts) = (trade.firm.machines, trade.firm.parts);
    let (lead, reader) = (Ctx::user(trade.lead), Ctx::user(trade.reader));
    let whole = db.run(&reader, |tx| report(tx, &views, KEY, days()))?;
    assert_eq!(*labels(&whole).last().unwrap(), "회사");

    // Of one segment there is only one thing to show, chosen or not.
    for params in [days(), days().set("segment", machines)] {
        let own = db.run(&lead, |tx| {
            let own = report(tx, &views, KEY, params)?;
            for row in own.rows.iter().filter(|row| row.opens.is_some()) {
                let shown = amount(row.cells.get(1)).abs()?;
                assert_eq!(behind(tx, row, 1)?.abs()?, shown, "{}", name(row));
            }
            Ok(own)
        })?;
        assert!(own.note.starts_with("설비사업부"), "{}", own.note);
        assert_eq!(
            labels(&own),
            ["과목", "2026년 12월", "2026년 11월", "늘고 줄음"]
        );
        for row in ["매출액", "매출원가", "판매비와관리비", "순이익"] {
            let here = figure(&own, row, "2026년 12월");
            assert_eq!(here, figure(&whole, row, "설비사업부"), "{row}");
        }
    }
    for other in [parts, trade.firm.common] {
        let refused = db.run(&lead, |tx| {
            report(tx, &views, KEY, days().set("segment", other))
        });
        let words = format!("{:?}", refused.map(|_| ()));
        assert!(words.contains("책임자인 부문"), "{words}");
    }
    let refused = db.run(&Ctx::user(trade.idle), |tx| report(tx, &views, KEY, days()));
    let words = format!("{:?}", refused.map(|_| ()));
    assert!(words.contains("책임자인 부문이 없습니다"), "{words}");

    // Of two there is a sum, and it isn't that of the company.
    step(&mut db, |tx| {
        tx.set(SEGMENT, trade.firm.common, "user_id", trade.lead)
    })?;
    let two = db.run(&lead, |tx| report(tx, &views, KEY, days()))?;
    assert_eq!(labels(&two), ["과목", "설비사업부", "공통", "맡은 부문"]);
    let sum = figure(&whole, "순이익", "설비사업부").add(figure(&whole, "순이익", "공통"))?;
    assert_eq!(figure(&two, "순이익", "맡은 부문"), sum);
    assert!(two.rows.iter().all(|row| row.cells.len() == 4));
    let months = db.run(&lead, |tx| {
        report(tx, &views, KEY, days().set("compare", "months"))
    })?;
    assert!(months.note.starts_with("맡은 부문"), "{}", months.note);
    assert_eq!(figure(&months, "순이익", "2026년 12월"), sum);

    // One that stands below another's is the top of what they see.
    step(&mut db, |tx| {
        tx.set(SEGMENT, trade.firm.common, "user_id", None::<i64>)?;
        let company = tx.xid("base.company")?;
        let above = tx.create(SEGMENT, vals! { "name" => "전체", "company_id" => company })?;
        tx.write(SEGMENT, &[machines, parts], vals! { "parent_id" => above })?;
        tx.set(SEGMENT, above, "user_id", trade.idle)
    })?;
    let own = db.run(&lead, |tx| report(tx, &views, KEY, days()))?;
    assert_eq!(
        figure(&own, "순이익", "2026년 12월"),
        figure(&whole, "순이익", "설비사업부")
    );
    let both = db.run(&Ctx::user(trade.idle), |tx| report(tx, &views, KEY, days()))?;
    assert_eq!(labels(&both), ["과목", "부품사업부", "설비사업부", "전체"]);
    Ok(())
}

#[test]
fn the_screens_show_nothing_of_others() -> Res<()> {
    let app = open(&MODULES)?;
    let (trade, secrets, own, foreign) = app.run(&Ctx::system(), |tx| {
        let trade = trade(tx)?;
        let secrets = secrets(tx, trade.firm.machines)?;
        let own = field("account_type")
            .is_in(RESULT)
            .and(field("state").eq("posted"));
        let mine = own.clone().and(field(OF).eq(trade.firm.machines));
        let theirs = own.and(field(OF).eq(trade.firm.parts));
        let mine = tx.search(ITEM, mine)?;
        let theirs = tx.search(ITEM, theirs)?;
        Ok((trade, secrets, mine, theirs))
    })?;
    let entry = app.run(&Ctx::system(), |tx| {
        Ok(tx.link(ITEM, foreign[0], "move_id")?.unwrap())
    })?;
    let secrets: Vec<String> = secrets.iter().map(|own| own.to_string()).collect();
    let mut lead = Browser::of(&app, trade.lead)?;
    let quiet = |lead: &Browser, place: &str| {
        let shown = format!("{:?}{:?}", lead.data("main", ""), lead.components("main"));
        let shown = shown.replace(',', "");
        let told = secrets.iter().find(|own| shown.contains(own.as_str()));
        assert!(told.is_none(), "{place}: {told:?}");
        shown
    };
    let line = "list/account.move.line";
    for place in [
        "home".to_string(),
        "report/segment.income".to_string(),
        format!("report/segment.income?segment={}", trade.firm.parts),
        "report/account.income".to_string(),
        "report/account.trial".to_string(),
        line.to_string(),
        format!("{line}?facets=no_segment"),
        format!("{line}?group={OF}"),
        format!("{line}?group=account_id"),
        format!("{line}?q=SI"),
        format!("form/account.move.line/{}", own[0]),
        format!("form/account.move.line/{}", foreign[0]),
        format!("form/account.move/{entry}"),
        "list/account.move".to_string(),
        "list/account.sale".to_string(),
        "list/account.account".to_string(),
        "list/segment.segment".to_string(),
        format!("form/segment.segment/{}", trade.firm.parts),
        format!("form/res.partner/{}", trade.firm.customer),
        format!("form/product.template/{}", trade.firm.bolt),
    ] {
        lead.visit(&place)?;
        quiet(&lead, &place);
    }
    // From the report to the lines, and from a line to itself: its entry has lines of others.
    lead.visit("report/segment.income")?;
    let rows = lead.data("main", "/rows");
    let id = rows.as_arr().unwrap()[0].str("id")?.to_string();
    lead.press("main", "table", "onOpen", &[("id", &id), ("field", "c1")])?;
    assert!(quiet(&lead, "the lines").contains("34000"));
    let rows = lead.data("main", "/rows");
    let id = rows.as_arr().unwrap()[0].str("id")?.to_string();
    lead.press("main", "table", "onOpen", &[("id", &id)])?;
    let at = lead.location();
    assert!(
        at.starts_with(&format!("form/account.move.line/{id}")),
        "{at}"
    );
    quiet(&lead, "the line");
    Ok(())
}
