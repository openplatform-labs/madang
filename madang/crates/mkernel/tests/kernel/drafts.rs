//! What a form shows before it is saved.

use crate::relations::with_sublines;
use crate::shop::{Shop, builder, dec, line, open, refused};
use mbase::Res;
use mkernel::*;

const WANT: &[&str] = &[
    "name",
    "partner_id",
    "partner_email",
    "date",
    "state",
    "total",
    "line_count",
    "line_ids.product_id",
    "line_ids.quantity",
    "line_ids.price",
    "line_ids.subtotal",
];

fn draft(shop: &mut Shop, id: Option<i64>, edits: Vals, change: Vals) -> Draft {
    shop.run(|tx| tx.draft("shop.order", id, edits, change, WANT))
        .unwrap()
}

fn total(draft: &Draft) -> Value {
    draft.values["total"].clone()
}

fn column(draft: &Draft, name: &str) -> Vec<(i64, Value)> {
    draft.lines["line_ids"]
        .iter()
        .map(|line| (line.id, line.values[name].clone()))
        .collect()
}

#[test]
fn a_new_form_step_by_step() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea, cup) = (shop.kim, shop.tea, shop.cup);
    let before = shop.dump().unwrap();
    let new = draft(&mut shop, None, vals! {}, vals! {});
    assert_eq!(new.values["state"], "draft".into());
    assert_eq!(new.values["name"], Value::Null, "no number is used up");
    assert!(new.changed.is_empty() && new.lines["line_ids"].is_empty());
    let step = draft(&mut shop, None, new.edits, vals! { "partner_id" => kim });
    assert_eq!(step.values["partner_email"], "kim@example.com".into());
    assert_eq!(step.changed, vec!["partner_email", "partner_id"]);
    let step = draft(
        &mut shop,
        None,
        step.edits,
        vals! { "line_ids" => vec![line(tea, 2)] },
    );
    assert_eq!(total(&step), dec(3000).into());
    let step = draft(
        &mut shop,
        None,
        step.edits,
        vals! { "line_ids" => vec![line(cup, 1)] },
    );
    assert_eq!(
        column(&step, "subtotal"),
        vec![(-1, dec(3000).into()), (-2, dec(12_000).into())]
    );
    assert_eq!(step.changed, vec!["line_count", "total", "line_ids"]);
    // The user types a price, and it stays while other things change.
    let price = vals! { "line_ids" => vec![Cmd::Update(-1, vals! { "price" => 1000 })] };
    let step = draft(&mut shop, None, step.edits, price);
    let more = vals! { "line_ids" => vec![Cmd::Update(-1, vals! { "quantity" => 5 })] };
    let step = draft(&mut shop, None, step.edits, more);
    assert_eq!(total(&step), dec(17_000).into());
    // Another product has its own price, now and in the steps after.
    let other = vals! { "line_ids" => vec![Cmd::Update(-1, vals! { "product_id" => cup })] };
    let step = draft(&mut shop, None, step.edits, other);
    assert_eq!(total(&step), dec(72_000).into());
    let step = draft(&mut shop, None, step.edits, vals! { "note" => "선물" });
    assert_eq!(total(&step), dec(72_000).into());
    // Nothing of this has touched the records.
    assert_eq!(shop.dump().unwrap(), before);
    let id = shop
        .run(|tx| tx.save("shop.order", None, 0, step.edits))
        .unwrap();
    shop.run(|tx| {
        assert_eq!(tx.dec("shop.order", id, "total")?, dec(72_000));
        assert_eq!(tx.text("shop.order", id, "name")?, "S0001");
        assert_eq!(tx.text("shop.order", id, "note")?, "선물");
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_line_that_is_taken_back_does_not_rename_the_others() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea, cup) = (shop.kim, shop.tea, shop.cup);
    let lines = vec![line(tea, 1), line(cup, 1), line(tea, 3)];
    let step = draft(
        &mut shop,
        None,
        vals! {},
        vals! { "partner_id" => kim, "line_ids" => lines },
    );
    let step = draft(
        &mut shop,
        None,
        step.edits,
        vals! { "line_ids" => vec![Cmd::Delete(-1)] },
    );
    assert_eq!(
        column(&step, "quantity"),
        vec![(-2, dec(1).into()), (-3, dec(3).into())]
    );
    let change =
        vals! { "line_ids" => vec![Cmd::Update(-2, vals! { "quantity" => 2 }), line(tea, 9)] };
    let step = draft(&mut shop, None, step.edits, change);
    let want = vec![
        (-2, dec(2).into()),
        (-3, dec(3).into()),
        (-4, dec(9).into()),
    ];
    assert_eq!(column(&step, "quantity"), want);
    let id = shop
        .run(|tx| tx.save("shop.order", None, 0, step.edits))
        .unwrap();
    assert_eq!(
        shop.run(|tx| tx.dec("shop.order", id, "total")).unwrap(),
        dec(42_000)
    );
    // The line that never was has not been made for a moment either.
    let lines = shop.run(|tx| tx.search("shop.line", Domain::All)).unwrap();
    assert_eq!(lines, vec![1, 2, 3]);
}

#[test]
fn a_saved_record_and_its_lines() {
    let mut shop = Shop::new().unwrap();
    let (tea, cup) = (shop.tea, shop.cup);
    let id = shop.order(&[(tea, 1), (cup, 1), (tea, 5)]).unwrap();
    let lines = shop
        .run(|tx| tx.links("shop.order", id, "line_ids"))
        .unwrap();
    let before = shop.dump().unwrap();
    let commands = vec![
        Cmd::Update(lines[0], vals! { "quantity" => 4 }),
        Cmd::Delete(lines[1]),
        line(cup, 2),
    ];
    let step = draft(
        &mut shop,
        Some(id),
        vals! {},
        vals! { "line_ids" => commands },
    );
    assert_eq!(total(&step), dec(6000 + 7500 + 24_000).into());
    assert_eq!(column(&step, "quantity")[2], (-1, dec(2).into()));
    let step = draft(
        &mut shop,
        Some(id),
        step.edits,
        vals! { "partner_email" => "x@example.com" },
    );
    assert_eq!(shop.dump().unwrap(), before);
    let seen = shop
        .run(|tx| tx.int("shop.order", id, "write_seq"))
        .unwrap();
    shop.run(|tx| tx.save("shop.order", Some(id), seen, step.edits))
        .unwrap();
    shop.run(|tx| {
        assert_eq!(tx.dec("shop.order", id, "total")?, dec(37_500));
        assert!(!tx.exists("shop.line", lines[1])?);
        assert_eq!(
            tx.text("shop.order", id, "partner_id.email")?,
            "x@example.com"
        );
        Ok(())
    })
    .unwrap();
    shop.db.audit().unwrap();
}

#[test]
fn handlers_warn_and_errors_leave_no_trace() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    let step = draft(
        &mut shop,
        None,
        vals! {},
        vals! { "partner_id" => kim, "line_ids" => vec![line(tea, 200)] },
    );
    assert_eq!(step.notices, vec!["수량이 많습니다."]);
    let before = shop.dump().unwrap();
    let bad = vals! { "line_ids" => vec![Cmd::Update(-9, vals! {})] };
    let result = shop.run(|tx| {
        let state = format!("{:?}", tx.savepoint());
        let result = tx.draft("shop.order", None, vals! {}, bad, WANT);
        assert_eq!(format!("{:?}", tx.savepoint()), state);
        assert!(refused(result).starts_with("not found:"));
        // The transaction itself goes on.
        tx.set("shop.partner", kim, "email", "still@example.com")
    });
    result.unwrap();
    assert_ne!(shop.dump().unwrap(), before);
}

fn fill_note(tx: &mut Tx, id: i64) -> Res<()> {
    let name = tx.text("shop.order", id, "partner_id.name")?;
    let lines = vec![Cmd::Create(vals! { "product_id" => 1 })];
    tx.write(
        "shop.order",
        &[id],
        vals! { "note" => format!("{name} 귀하"), "line_ids" => lines },
    )
}

fn shout(tx: &mut Tx, id: i64) -> Res<()> {
    let note = tx.text("shop.order", id, "note")?;
    tx.set("shop.order", id, "note", format!("{note}!"))
}

#[test]
fn what_handlers_write_is_saved_too() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .onchange(&["partner_id"], fill_note)
        .onchange(&["note"], shout)
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let (kim, lee) = (shop.kim, shop.lee);
    let step = draft(&mut shop, None, vals! {}, vals! { "partner_id" => kim });
    // Each handler runs once, also after another one, and doesn't call itself.
    assert_eq!(step.edits.value("note"), "김가네 귀하!".into());
    assert_eq!(column(&step, "quantity"), vec![(-1, dec(1).into())]);
    let step = draft(
        &mut shop,
        None,
        step.edits,
        vals! { "date" => crate::shop::day("2026-01-01") },
    );
    assert_eq!(step.edits.value("note"), "김가네 귀하!".into());
    assert_eq!(column(&step, "quantity").len(), 1);
    let id = shop
        .run(|tx| tx.save("shop.order", None, 0, step.edits))
        .unwrap();
    assert_eq!(
        shop.run(|tx| tx.text("shop.order", id, "note")).unwrap(),
        "김가네 귀하!"
    );
    // Outside a form no handler runs.
    shop.run(|tx| tx.set("shop.order", id, "partner_id", lee))
        .unwrap();
    assert_eq!(
        shop.run(|tx| tx.text("shop.order", id, "note")).unwrap(),
        "김가네 귀하!"
    );
}

#[test]
fn a_clerk_drafts_with_the_rights_of_a_clerk() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    let id = shop.order(&[(tea, 1)]).unwrap();
    let clerk = Ctx::user(shop.user("clerk", &["shop.clerk"]).unwrap());
    let change = vals! { "partner_id" => kim, "line_ids" => vec![line(tea, 2)] };
    let step = shop
        .db
        .run(&clerk, |tx| {
            tx.draft("shop.order", None, vals! {}, change, WANT)
        })
        .unwrap();
    assert_eq!(total(&step), dec(3000).into());
    shop.db
        .run(&clerk, |tx| tx.save("shop.order", None, 0, step.edits))
        .unwrap();
    let secret = shop.db.run(&clerk, |tx| {
        tx.draft(
            "shop.order",
            None,
            vals! {},
            vals! { "partner_id" => kim },
            &["partner_id.limit"],
        )
    });
    assert!(refused(secret).starts_with("access:"));
    let branch = shop
        .run(|tx| tx.create("res.company", vals! { "name" => "분점" }))
        .unwrap();
    shop.run(|tx| tx.set("shop.order", id, "company_id", branch))
        .unwrap();
    let foreign = shop.db.run(&clerk, |tx| {
        tx.draft("shop.order", Some(id), vals! {}, vals! {}, WANT)
    });
    assert!(refused(foreign).starts_with("access:"));
}

#[test]
fn a_member_draft_lends_the_fields_of_its_partner() {
    let mut shop = Shop::new().unwrap();
    let want = &["name", "card", "full_name"];
    let step = shop
        .run(|tx| {
            tx.draft(
                "shop.member",
                None,
                vals! {},
                vals! { "name" => "최", "card" => "7" },
                want,
            )
        })
        .unwrap();
    assert_eq!(step.values["full_name"], "최".into());
    let step = shop
        .run(|tx| {
            tx.draft(
                "shop.member",
                None,
                step.edits,
                vals! { "card" => "8" },
                want,
            )
        })
        .unwrap();
    let id = shop
        .run(|tx| tx.save("shop.member", None, 0, step.edits))
        .unwrap();
    shop.run(|tx| {
        assert_eq!(tx.text("shop.member", id, "partner_id.name")?, "최");
        assert_eq!(tx.text("shop.member", id, "card")?, "8");
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_draft_needs_no_complete_record_and_runs_no_hooks() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .on_create(refuse)
        .on_change(&["note"], refuse)
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let step = draft(&mut shop, None, vals! {}, vals! { "note" => "메모" });
    assert_eq!(step.values["partner_id"], Value::Null);
}

fn refuse(_: &mut Tx, _: &[i64]) -> Res<()> {
    Err(mbase::Error::Invalid(
        "초안에서는 돌지 않습니다.".to_string(),
    ))
}

#[test]
fn a_draft_can_be_saved_when_lines_went_along() {
    let mut shop = open(with_sublines()).unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1), (tea, 2), (tea, 3)]).unwrap();
    let edits = shop
        .run(|tx| {
            let lines = tx.links("shop.order", id, "line_ids")?;
            tx.set("shop.line", lines[1], "above_id", lines[0])?;
            let change = vals! { "line_ids" => vec![Cmd::Delete(lines[0])] };
            Ok(tx
                .draft("shop.order", Some(id), vals! {}, change, &["total"])?
                .edits)
        })
        .unwrap();
    let seen = shop
        .run(|tx| tx.int("shop.order", id, "write_seq"))
        .unwrap();
    shop.run(|tx| tx.save("shop.order", Some(id), seen, edits))
        .unwrap();
}

#[test]
fn a_draft_moves_a_line() {
    let mut shop = Shop::new().unwrap();
    let tea = shop.tea;
    let one = shop.order(&[(tea, 1), (tea, 2)]).unwrap();
    let two = shop.order(&[(tea, 5)]).unwrap();
    let line = shop
        .run(|tx| Ok(tx.links("shop.order", one, "line_ids")?[0]))
        .unwrap();
    // On the form of one, the line gets another order.
    let change = vals! { "line_ids" => vec![Cmd::Update(line, vals! { "order_id" => two })] };
    let step = draft(&mut shop, Some(one), vals! {}, change);
    assert_eq!(step.values["total"], dec(3000).into());
    let seen = shop
        .run(|tx| tx.int("shop.order", one, "write_seq"))
        .unwrap();
    shop.run(|tx| tx.save("shop.order", Some(one), seen, step.edits))
        .unwrap();
    shop.run(|tx| {
        assert_eq!(tx.link("shop.line", line, "order_id")?, Some(two));
        assert_eq!(tx.dec("shop.order", one, "total")?, dec(3000));
        assert_eq!(tx.dec("shop.order", two, "total")?, dec(9000));
        Ok(())
    })
    .unwrap();
}

fn careful(tx: &mut Tx, id: i64) -> Res<()> {
    let tea = tx.find("shop.product", field("name").eq("녹차"))?;
    tx.attempt(|tx| {
        tx.write("shop.order", &[id], vals! { "line_ids" => vec![Cmd::Create(vals! { "product_id" => tea }), Cmd::Create(vals! {})] })
    })
}

#[test]
fn attempt_in_a_draft_checks_nothing() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .onchange(&["note"], careful)
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let step = shop
        .run(|tx| {
            tx.draft(
                "shop.order",
                None,
                vals! {},
                vals! { "note" => "x" },
                &["line_ids.quantity"],
            )
        })
        .unwrap();
    assert_eq!(step.lines["line_ids"].len(), 2);
}

#[test]
fn a_draft_refuses_what_saving_refuses() {
    let mut shop = Shop::new().unwrap();
    let done = || vals! { "state" => "done" };
    for (edits, change) in [(vals! {}, done()), (done(), vals! {})] {
        let step = shop.run(|tx| tx.draft("shop.order", None, edits, change, &["state"]));
        assert!(refused(step).starts_with("access:"));
    }
}

fn lock_state(tx: &mut Tx, id: i64) -> Res<()> {
    tx.set("shop.order", id, "state", "open")
}

#[test]
fn a_handler_can_not_set_what_will_not_be_saved() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .onchange(&["note"], lock_state)
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let text = refused(shop.run(|tx| {
        tx.draft(
            "shop.order",
            None,
            vals! {},
            vals! { "note" => "x" },
            &["state"],
        )
    }));
    assert!(text.contains("shop.order.state"), "{text}");
}

fn breed(tx: &mut Tx, id: i64) -> Res<()> {
    let order = tx.link("shop.line", id, "order_id")?;
    tx.create("shop.line", vals! { "order_id" => order, "sequence" => 1 })
        .map(|_| ())
}

#[test]
fn handlers_that_cause_each_other_are_stopped() {
    let mut b = builder().unwrap();
    b.extend("shop.line")
        .onchange(&["sequence"], breed)
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    let change = vals! { "line_ids" => vec![line(tea, 1)] };
    let step = shop.run(|tx| tx.draft("shop.order", Some(id), vals! {}, change, &["total"]));
    assert!(refused(step).contains("without end"));
}

#[test]
fn no_change_on_a_form_leaves_a_trace() {
    let mut shop = Shop::new().unwrap();
    let (kim, lee, tea) = (shop.kim, shop.lee, shop.tea);
    let id = shop.order(&[(tea, 1), (tea, 2)]).unwrap();
    let member = shop
        .run(|tx| tx.create("shop.member", vals! { "name" => "최", "card" => "1" }))
        .unwrap();
    shop.run(|tx| {
        let lines = tx.links("shop.order", id, "line_ids")?;
        tx.set("shop.line", lines[0], "quantity", 9)?;
        let (records, state) = (tx.dump()?, format!("{:?}", tx.savepoint()));
        let changes = vec![
            ("shop.order", Some(id), vals! { "line_ids" => vec![Cmd::Clear], "partner_id" => lee, "partner_email" => "x" }),
            ("shop.order", None, vals! { "partner_id" => lee, "line_ids" => vec![line(tea, 200)] }),
            ("shop.member", Some(member), vals! { "name" => "박", "tag_ids" => vec![Cmd::Create(vals! { "name" => "새" })] }),
            ("shop.member", None, vals! { "name" => "박", "parent_id" => kim }),
            ("shop.partner", Some(kim), vals! { "parent_id" => kim }),
            ("shop.partner", Some(kim), vals! { "tag_ids" => vec![999] }),
        ];
        for (model, id, change) in changes {
            let _ = tx.draft(model, id, vals! {}, change, &["create_date"]);
            assert_eq!(tx.dump()?, records);
            assert_eq!(format!("{:?}", tx.savepoint()), state);
        }
        Ok(())
    }).unwrap();
    shop.db.audit().unwrap();
}

#[test]
fn edits_do_not_change_when_nothing_does() {
    let mut shop = Shop::new().unwrap();
    let clerk = Ctx::user(shop.user("clerk", &["shop.clerk"]).unwrap());
    let (kim, tea) = (shop.kim, shop.tea);
    let mut edits = vals! {};
    let mut change = vals! { "partner_id" => kim, "line_ids" => vec![line(tea, 2)] };
    for round in 0..4 {
        let step = shop
            .db
            .run(&clerk, |tx| {
                tx.draft(
                    "shop.order",
                    None,
                    edits.clone(),
                    change.clone(),
                    &["total"],
                )
            })
            .unwrap();
        if round > 0 {
            assert_eq!(step.edits, edits);
        }
        edits = step.edits;
        change = vals! {};
    }
}

#[test]
fn save_of_nothing_is_no_change() {
    let mut shop = Shop::new().unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    let before = shop.dump().unwrap();
    let step = shop
        .run(|tx| {
            tx.draft(
                "shop.order",
                Some(id),
                vals! {},
                vals! {},
                &["total", "line_ids.price"],
            )
        })
        .unwrap();
    assert!(step.edits.is_empty(), "{:?}", step.edits);
    let seen = shop
        .run(|tx| tx.int("shop.order", id, "write_seq"))
        .unwrap();
    shop.run(|tx| tx.save("shop.order", Some(id), seen, step.edits))
        .unwrap();
    assert_eq!(shop.dump().unwrap(), before);
}

fn note_if_new(tx: &mut Tx, id: i64) -> Res<()> {
    let word = if tx.is_new("shop.order", id)? {
        "new"
    } else {
        "saved"
    };
    tx.notice(word);
    Ok(())
}

#[test]
fn a_handler_can_tell_a_new_record_from_a_saved_one() -> Res<()> {
    let mut b = builder()?;
    b.extend("shop.order")
        .onchange(&["note"], note_if_new)
        .done()?;
    let mut shop = open(b)?;
    let tea = shop.tea;
    let order = shop.order(&[(tea, 1)])?;
    let note = || vals! { "note" => "급함" };
    let new = draft(&mut shop, None, vals! {}, note());
    assert_eq!(new.notices, ["new"]);
    // Also if the edits of the first step are there again.
    let new = draft(&mut shop, None, new.edits, vals! { "note" => "아님" });
    assert_eq!(new.notices, ["new"]);
    let saved = draft(&mut shop, Some(order), vals! {}, note());
    assert_eq!(saved.notices, ["saved"]);
    Ok(())
}

#[test]
fn a_record_is_not_its_own_line() -> Res<()> {
    let mut b = builder()?;
    b.extend("shop.partner")
        .field("member_ids", one2many("회원", "shop.member", "partner_id"))
        .done()?;
    let mut shop = open(b)?;
    // The member lends `member_ids` from its partner, and is one of them.
    let want = ["name", "card"];
    let change = vals! { "name" => "한결", "card" => "M-2" };
    let new = shop.run(|tx| tx.draft("shop.member", None, vals! {}, change, &want))?;
    assert!(!new.edits.has("member_ids"));
    let more = vals! { "card" => "M-3" };
    let new = shop.run(|tx| tx.draft("shop.member", None, new.edits, more, &want))?;
    let member = shop.run(|tx| tx.save("shop.member", None, 0, new.edits))?;
    let more = vals! { "card" => "M-4" };
    let old = shop.run(|tx| tx.draft("shop.member", Some(member), vals! {}, more, &want))?;
    assert_eq!(old.edits, vals! { "card" => "M-4" });
    Ok(())
}

fn home(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if let Some(order) = tx.link("shop.line", *id, "order_id")? {
            tx.assign("shop.line", *id, "home_id", order)?;
        }
    }
    Ok(())
}

/// As an invoice has its items, and the ledger has them with others.
#[test]
fn a_line_in_two_lists_of_a_form_is_made_once() -> Res<()> {
    let mut b = builder()?;
    b.extend("shop.line")
        .field(
            "home_id",
            many2one("장부", "shop.order")
                .compute(home, &["order_id"])
                .stored()
                .editable(),
        )
        .done()?;
    b.extend("shop.order")
        .field("all_line_ids", one2many("모든 줄", "shop.line", "home_id"))
        .done()?;
    let mut shop = open(b)?;
    let (kim, tea, cup) = (shop.kim, shop.tea, shop.cup);
    let want = ["line_ids.quantity", "all_line_ids.quantity"];
    let step = |shop: &mut Shop, id: Option<i64>, edits: Vals, commands: Vec<Cmd>| {
        let change = vals! { "line_ids" => commands };
        shop.run(|tx| tx.draft("shop.order", id, edits, change, &want))
    };
    let first = vals! { "partner_id" => kim };
    let new = step(&mut shop, None, first, vec![line(tea, 1)])?;
    let more = Cmd::Update(-1, vals! { "quantity" => 2 });
    let new = step(&mut shop, None, new.edits, vec![more, line(cup, 5)])?;
    assert_eq!(
        column(&new, "quantity"),
        [(-1, dec(2).into()), (-2, dec(5).into())]
    );
    // It is shown where it was made, until it is saved.
    assert!(new.lines["all_line_ids"].is_empty());
    let id = shop.run(|tx| tx.save("shop.order", None, 0, new.edits))?;
    let lines = shop.run(|tx| tx.links("shop.order", id, "all_line_ids"))?;
    assert_eq!(lines.len(), 2);

    let dearer = Cmd::Update(lines[0], vals! { "quantity" => 3 });
    let old = step(&mut shop, Some(id), vals! {}, vec![dearer, line(tea, 7)])?;
    let old = step(&mut shop, Some(id), old.edits, vec![Cmd::Delete(lines[1])])?;
    let old = step(&mut shop, Some(id), old.edits, vec![])?;
    assert_eq!(old.lines["all_line_ids"].len(), 1);
    let seen = shop.run(|tx| tx.int("shop.order", id, "write_seq"))?;
    shop.run(|tx| tx.save("shop.order", Some(id), seen, old.edits))?;
    shop.run(|tx| {
        let found = tx.links("shop.order", id, "all_line_ids")?;
        assert_eq!(tx.sum("shop.line", &found, "quantity")?, dec(10));
        assert_eq!(tx.links("shop.order", id, "line_ids")?, found);
        Ok(())
    })?;
    shop.db.audit()
}

fn keep_half_price(tx: &mut Tx, id: i64) -> Res<()> {
    tx.set("shop.order", id, "note", "반값")
}

fn haggled(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text("shop.order", *id, "note")? != "반값" {
            tx.assign("shop.order", *id, "haggled", 50)?;
        }
    }
    Ok(())
}

/// A handler that only notes that a computed value has to stay shows it once and loses it with the next step.
#[test]
fn a_form_that_would_save_something_else_is_a_mistake() -> Res<()> {
    let mut b = builder()?;
    b.extend("shop.order")
        .field(
            "haggled",
            integer("깎은 값")
                .compute(haggled, &["note"])
                .stored()
                .editable(),
        )
        .field("reason", text("까닭"))
        .onchange(&["reason"], keep_half_price)
        .done()?;
    let mut shop = open(b)?;
    let change = vals! { "reason" => "단골" };
    let result = shop.run(|tx| tx.draft("shop.order", None, vals! {}, change, &["haggled"]));
    let text = refused(result);
    assert!(text.contains("shows haggled otherwise"), "{text}");
    Ok(())
}
