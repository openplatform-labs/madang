//! What is taken back leaves nothing behind: no record, no index entry, no pending computation.

use crate::shop::{Shop, builder, dec, open, order, refused};
use mbase::{Error, Res};
use mkernel::*;

#[test]
fn a_failed_transaction_changes_nothing() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea, cup) = (shop.kim, shop.tea, shop.cup);
    let id = shop.order(&[(tea, 1)]).unwrap();
    let before = shop.dump().unwrap();
    let result = shop.run(|tx| {
        tx.create("shop.order", order(kim, &[(cup, 3), (tea, 1)]))?;
        tx.set("shop.partner", kim, "name", "박가네")?;
        tx.delete("shop.order", &[id])?;
        assert!(!tx.exists("shop.order", id)?);
        Err::<(), Error>(Error::Invalid("그만".to_string()))
    });
    assert_eq!(refused(result), "invalid: 그만");
    assert_eq!(shop.dump().unwrap(), before);
    shop.db.audit().unwrap();
    // The number of the lost order is given out again.
    let next = shop.order(&[(tea, 1)]).unwrap();
    let name = shop.run(|tx| tx.text("shop.order", next, "name")).unwrap();
    assert_eq!(name, "S0002");
}

#[test]
fn a_savepoint_restores_pending_work_exactly() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea, cup) = (shop.kim, shop.tea, shop.cup);
    let id = shop.order(&[(tea, 1), (cup, 1)]).unwrap();
    shop.run(|tx| {
        let lines = tx.links("shop.order", id, "line_ids")?;
        // Leaves totals to compute, checks to run and values to track.
        tx.set("shop.line", lines[0], "quantity", 2)?;
        tx.set("shop.order", id, "partner_id", kim)?;
        let (records, pending) = (tx.dump()?, format!("{:?}", tx.savepoint()));
        let savepoint = tx.savepoint();
        tx.set("shop.line", lines[1], "quantity", 7)?;
        assert_eq!(tx.dec("shop.order", id, "total")?, dec(87_000));
        tx.delete("shop.line", &[lines[0]])?;
        tx.create("shop.order", order(kim, &[(tea, 1)]))?;
        tx.rollback_to(savepoint)?;
        assert_eq!(tx.dump()?, records);
        assert_eq!(format!("{:?}", tx.savepoint()), pending);
        assert_eq!(tx.dec("shop.order", id, "total")?, dec(15_000));
        Ok(())
    })
    .unwrap();
    shop.db.audit().unwrap();
}

#[test]
fn an_attempt_goes_through_or_leaves_no_trace() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    let id = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| {
        let records = tx.dump()?;
        let state = tx.savepoint();
        let failed = tx.attempt(|tx| {
            tx.set("shop.order", id, "note", "고침")?;
            // Not allowed without lines, which only shows when all is checked.
            let empty = tx.create("shop.order", vals! { "partner_id" => kim })?;
            tx.set("shop.order", empty, "state", "open")
        });
        assert!(refused(failed).starts_with("invalid: 품목이 없는"));
        assert_eq!(tx.dump()?, records);
        assert_eq!(format!("{:?}", tx.savepoint()), format!("{state:?}"));
        tx.attempt(|tx| tx.set("shop.order", id, "note", "됐음"))
    })
    .unwrap();
    let note = shop.run(|tx| tx.text("shop.order", id, "note")).unwrap();
    assert_eq!(note, "됐음");
}

#[test]
fn an_attempt_does_not_check_what_is_unfinished_outside() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    shop.run(|tx| {
        let id = tx.create(
            "shop.order",
            vals! { "partner_id" => kim, "state" => "open" },
        )?;
        tx.attempt(|tx| tx.set("shop.partner", kim, "email", "new@example.com"))?;
        tx.write(
            "shop.order",
            &[id],
            vals! { "line_ids" => vec![crate::shop::line(tea, 1)] },
        )
    })
    .unwrap();
}

#[test]
fn an_error_that_is_swallowed_halfway_stops_the_commit() {
    let mut shop = Shop::new().unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    let before = shop.dump().unwrap();
    let result = shop.run(|tx| {
        let missing = vals! { "note" => "반쯤", "line_ids" => vec![Cmd::Delete(999)] };
        assert!(tx.write("shop.order", &[id], missing).is_err());
        // Even though the caller goes on as if nothing had happened.
        Ok(())
    });
    assert!(refused(result).starts_with("not found:"));
    assert_eq!(shop.dump().unwrap(), before);
}

#[test]
fn two_people_can_not_overwrite_each_other() {
    let mut shop = Shop::new().unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    let seen = shop
        .run(|tx| tx.int("shop.order", id, "write_seq"))
        .unwrap();
    let save = |note: &str| vals! { "note" => note };
    shop.run(|tx| tx.save("shop.order", Some(id), seen, save("먼저")))
        .unwrap();
    let second = shop.run(|tx| tx.save("shop.order", Some(id), seen, save("나중")));
    assert!(refused(second).starts_with("conflict:"));
    // A change to its lines is a change to the document.
    let seen = shop
        .run(|tx| tx.int("shop.order", id, "write_seq"))
        .unwrap();
    shop.run(|tx| {
        let line = tx.links("shop.order", id, "line_ids")?[0];
        let lines = vec![Cmd::Update(line, vals! { "quantity" => 5 })];
        tx.write("shop.order", &[id], vals! { "line_ids" => lines })
    })
    .unwrap();
    let third = shop.run(|tx| tx.save("shop.order", Some(id), seen, save("나중")));
    assert!(refused(third).starts_with("conflict:"));
}

#[test]
fn writing_the_same_value_changes_nothing() {
    let mut shop = Shop::new().unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    let before = shop.dump().unwrap();
    shop.run(|tx| {
        tx.write(
            "shop.order",
            &[id],
            vals! { "note" => "", "state" => "draft" },
        )
    })
    .unwrap();
    assert_eq!(shop.dump().unwrap(), before);
}

#[test]
fn who_and_when_are_kept() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    let clerk = shop.user("clerk", &["shop.clerk"]).unwrap();
    let id = shop.order(&[(tea, 1)]).unwrap();
    let later = mbase::DateTime::from_secs(crate::shop::NOW + 60).unwrap();
    shop.db.clock().set(later);
    shop.db
        .run(&Ctx::user(clerk), |tx| {
            tx.set("shop.partner", kim, "email", "a@example.com")?;
            tx.set("shop.order", id, "note", "봄")
        })
        .unwrap();
    shop.run(|tx| {
        assert_eq!(tx.link("shop.order", id, "create_uid")?, Some(1));
        assert_eq!(tx.link("shop.order", id, "write_uid")?, Some(clerk));
        assert_eq!(tx.datetime("shop.order", id, "write_date")?, Some(later));
        assert!(tx.datetime("shop.order", id, "create_date")? < Some(later));
        Ok(())
    })
    .unwrap();
}

#[test]
fn after_a_transaction_that_was_cut_off_nothing_runs() {
    let mut shop = Shop::new().unwrap();
    let kim = shop.kim;
    let cut = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        shop.run(|tx| -> mbase::Res<()> {
            tx.set("shop.partner", kim, "name", "반쯤")?;
            panic!("cut off")
        })
    }));
    assert!(cut.is_err());
    // The half-done change is still in memory, so nobody may see it or build on it.
    assert!(refused(shop.run(|tx| tx.text("shop.partner", kim, "name"))).starts_with("bug:"));
    // Even less may it get into a snapshot.
    assert!(refused(shop.db.checkpoint()).starts_with("bug:"));
    assert!(refused(shop.db.audit()).starts_with("bug:"));
    shop.is_lost = true;
}

fn note_new(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    tx.write("shop.partner", ids, vals! { "email" => "hook@example.com" })
}

fn try_partner(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let made = tx.attempt(|tx| tx.create("shop.partner", vals! { "name" => "안쪽" }))?;
    tx.set("shop.order", ids[0], "partner_id", made)?;
    Ok(Outcome::Done)
}

#[test]
fn an_attempt_in_an_action_runs_its_own_hooks() {
    let mut b = builder().unwrap();
    b.extend("shop.partner").on_create(note_new).done().unwrap();
    b.extend("shop.order")
        .action(Action::new("try", "시도", try_partner))
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| tx.run_action("shop.order", "try", &[id], &vals! {}))
        .unwrap();
    assert_eq!(
        shop.run(|tx| tx.text("shop.order", id, "partner_email"))
            .unwrap(),
        "hook@example.com"
    );
}

#[test]
fn a_failed_write_does_not_lose_a_pending_computation() {
    let mut shop = Shop::new().unwrap();
    let (tea, cup) = (shop.tea, shop.cup);
    let id = shop.order(&[(tea, 1)]).unwrap();
    let row = shop
        .run(|tx| Ok(tx.links("shop.order", id, "line_ids")?[0]))
        .unwrap();
    // The price is due when a write of another one fails before it has changed anything.
    shop.run(|tx| {
        tx.set("shop.line", row, "product_id", cup)?;
        let wrong = vals! { "price" => 5, "order_id" => 999 };
        assert!(refused(tx.write("shop.line", &[row], wrong)).starts_with("not found:"));
        Ok(())
    })
    .unwrap();
    assert_eq!(
        shop.run(|tx| tx.dec("shop.line", row, "price")).unwrap(),
        dec(12_000)
    );
}

#[test]
fn attempts_in_attempts() {
    let mut shop = Shop::new().unwrap();
    let (kim, tea) = (shop.kim, shop.tea);
    let id = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| {
        let line = tx.links("shop.order", id, "line_ids")?[0];
        tx.set("shop.line", line, "quantity", 2)?;
        let outer = tx.attempt(|tx| {
            tx.set("shop.line", line, "quantity", 3)?;
            let inner = tx.attempt(|tx| {
                tx.set("shop.line", line, "quantity", 4)?;
                tx.set("shop.partner", kim, "parent_id", kim)
            });
            assert!(refused(inner).starts_with("invalid:"));
            assert_eq!(tx.dec("shop.order", id, "total")?, dec(4500));
            tx.attempt(|tx| tx.set("shop.line", line, "quantity", 5))?;
            tx.next_number("shop.order", tx.today())?;
            Err::<(), Error>(Error::Invalid("밖".to_string()))
        });
        assert_eq!(refused(outer), "invalid: 밖");
        assert_eq!(tx.dec("shop.order", id, "total")?, dec(3000));
        assert_eq!(tx.next_number("shop.order", tx.today())?, "S0002");
        // An error that is not wrapped can't be forgotten, even if an attempt around it has failed before.
        let _ = tx.set("shop.partner", kim, "name", "");
        Ok(())
    })
    .unwrap_err();
    assert_eq!(
        shop.run(|tx| tx.next_number("shop.order", tx.today()))
            .unwrap(),
        "S0002"
    );
    shop.db.audit().unwrap();
}

fn keep_note(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let note = tx.text("shop.order", *id, "note")?;
        tx.create("shop.tag", vals! { "name" => note })?;
    }
    Ok(())
}

fn note_twice(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.write("shop.order", ids, vals! { "note" => "반쯤" })?;
    tx.attempt(|tx| tx.create("shop.partner", vals! { "name" => "안쪽" }))?;
    tx.write("shop.order", ids, vals! { "note" => "다" })?;
    Ok(Outcome::Done)
}

#[test]
fn an_attempt_leaves_the_hooks_of_what_came_before_for_later() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .on_change(&["note"], keep_note)
        .action(Action::new("twice", "두 번", note_twice))
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let tea = shop.tea;
    let id = shop.order(&[(tea, 1)]).unwrap();
    shop.run(|tx| {
        tx.run_action("shop.order", "twice", &[id], &vals! {})?;
        let tags = tx.search("shop.tag", Domain::All)?;
        assert_eq!(tags.len(), 1);
        assert_eq!(tx.text("shop.tag", tags[0], "name")?, "다");
        Ok(())
    })
    .unwrap();
}

fn write_twice(tx: &mut Tx, id: i64) -> Res<()> {
    tx.together(|tx| {
        tx.set("shop.order", id, "note", "반쯤")?;
        tx.set("shop.order", id, "note", "다")
    })
}

fn write_from_hook(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for order in tx.search("shop.order", field("partner_id").is_in(ids.to_vec()))? {
        write_twice(tx, order)?;
    }
    Ok(())
}

#[test]
fn hooks_see_only_the_end_of_writes_that_belong_together() {
    let mut b = builder().unwrap();
    b.extend("shop.order")
        .on_change(&["note"], keep_note)
        .done()
        .unwrap();
    b.extend("shop.partner")
        .on_change(&["email"], write_from_hook)
        .done()
        .unwrap();
    let mut shop = open(b).unwrap();
    let (tea, kim) = (shop.tea, shop.kim);
    let id = shop.order(&[(tea, 1)]).unwrap();
    let tags = |shop: &mut Shop| {
        shop.run(|tx| {
            let mut names = Vec::new();
            for tag in tx.search("shop.tag", Domain::All)? {
                names.push(tx.text("shop.tag", tag, "name")?);
            }
            names.sort();
            Ok(names)
        })
        .unwrap()
    };
    shop.run(|tx| write_twice(tx, id)).unwrap();
    assert_eq!(tags(&mut shop), ["다"]);
    shop.run(|tx| tx.set("shop.order", id, "note", "처음"))
        .unwrap();
    // The same where a hook calls it.
    shop.run(|tx| {
        assert_eq!(tx.link("shop.order", id, "partner_id")?, Some(kim));
        tx.set("shop.partner", kim, "email", "new@example.com")
    })
    .unwrap();
    assert_eq!(tags(&mut shop), ["다", "다", "처음"]);
}
