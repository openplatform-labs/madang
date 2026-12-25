//! Who sees and changes what.

use crate::setup::*;
use app_account::entry;
use app_sale::{line, order};
use app_stock::transfer;
use mbase::{Error, Res};
use mkernel::*;

struct Two {
    shop: Shop,
    customer: i64,
    help: i64,
    /// One of ann, with a delivery and an invoice.
    id: i64,
}

fn two() -> Res<Two> {
    let mut shop = Shop::new()?;
    let ann = shop.people.ann;
    let (customer, help, boxes) = shop.system(|tx| {
        let customer = partner(tx, "모의상사")?;
        let help = service(tx, "상담", "10000")?;
        Ok((customer, help, goods(tx, "포장 상자", "1000", 20)?))
    })?;
    let id = shop.as_user(ann, |tx| {
        let id = sell(tx, customer, &[(help, 1), (boxes, 2)])?;
        press(tx, id, "invoice")?;
        Ok(id)
    })?;
    Ok(Two {
        shop,
        customer,
        help,
        id,
    })
}

#[test]
fn everybody_sees_the_orders_that_concern_them() -> Res<()> {
    let Two { mut shop, id, .. } = two()?;
    let people = shop.people;
    let own = shop.system(|tx| line_of(tx, id, 0))?;
    for (user, sees) in [
        (people.ann, true),
        (people.ben, false),
        (people.all, true),
        (people.boss, true),
        (people.clerk, true),
    ] {
        shop.as_user(user, |tx| {
            assert_eq!(tx.count(order::MODEL, Domain::All)?, usize::from(sees));
            assert_eq!(tx.count(line::MODEL, Domain::All)?, 2 * usize::from(sees));
            assert_eq!(tx.may_record(order::MODEL, id, Access::Read)?, sees);
            if !sees {
                assert!(tx.attempt(|tx| tx.text(order::MODEL, id, "name")).is_err());
                assert!(
                    tx.attempt(|tx| tx.set(line::MODEL, own, "quantity", 9))
                        .is_err()
                );
                assert!(tx.attempt(|tx| press(tx, id, "cancel")).is_err());
            }
            Ok(())
        })?;
    }
    shop.end()
}

#[test]
fn an_order_without_a_seller_is_everybodys() -> Res<()> {
    let Two {
        mut shop,
        customer,
        help,
        ..
    } = two()?;
    let people = shop.people;
    let free = shop.as_user(people.all, |tx| {
        let id = quote(tx, customer, &[(help, 1)])?;
        tx.set(order::MODEL, id, "user_id", Value::Null)?;
        Ok(id)
    })?;
    shop.as_user(people.ben, |tx| {
        assert!(tx.may_record(order::MODEL, free, Access::Update)?);
        tx.set(order::MODEL, free, "user_id", tx.uid())
    })?;
    shop.as_user(people.ann, |tx| {
        assert!(!tx.may_record(order::MODEL, free, Access::Read)?);
        Ok(())
    })?;
    shop.end()
}

#[test]
fn a_seller_sees_what_follows_from_the_order_and_changes_nothing_there() -> Res<()> {
    let Two { mut shop, id, .. } = two()?;
    let people = shop.people;
    let (out, made) = shop.system(|tx| {
        Ok((
            open_deliveries(tx, id)?[0],
            tx.search(entry::MODEL, field("sale_order_ids").eq(id))?[0],
        ))
    })?;
    shop.as_user(people.ann, |tx| {
        assert_eq!(tx.text(transfer::MODEL, out, "origin")?, "S2612-00001");
        assert!(!tx.may_record(transfer::MODEL, out, Access::Update)?);
        let done = tx.attempt(|tx| tx.run_action(transfer::MODEL, "complete", &[out], &vals! {}));
        assert!(done.is_err());
        let posted = tx.attempt(|tx| tx.run_action(entry::MODEL, "post", &[made], &vals! {}));
        assert!(posted.is_err());
        Ok(())
    })?;
    shop.as_user(people.ben, |tx| {
        assert!(!tx.may_record(transfer::MODEL, out, Access::Read)?);
        assert!(!tx.may_record(entry::MODEL, made, Access::Read)?);
        Ok(())
    })?;
    shop.end()
}

#[test]
fn the_warehouse_sends_goods_without_seeing_what_they_cost() -> Res<()> {
    let Two { mut shop, id, .. } = two()?;
    let people = shop.people;
    let out = shop.system(|tx| Ok(open_deliveries(tx, id)?[0]))?;
    shop.as_user(people.keeper, |tx| {
        tx.run_action(transfer::MODEL, "complete", &[out], &vals! {})?;
        assert_eq!(tx.text(transfer::MODEL, out, "state")?, "done");
        assert!(tx.attempt(|tx| tx.dec(order::MODEL, id, "total")).is_err());
        Ok(())
    })?;
    // The seller sees at once that the goods are gone and can be invoiced.
    shop.as_user(people.ann, |tx| {
        assert_eq!(standing(tx, id)?, four("full", "due", "11000", "2200"));
        Ok(())
    })?;
    shop.end()
}

#[test]
fn the_books_read_orders_but_press_no_button() -> Res<()> {
    let Two { mut shop, id, .. } = two()?;
    let clerk = shop.people.clerk;
    shop.as_user(clerk, |tx| {
        assert_eq!(tx.dec(order::MODEL, id, "total")?, dec("13200"));
        for action in ["invoice", "cancel", "lock", "finish", "deposit"] {
            let args = vals! { "percent" => 10 };
            let tried = tx.attempt(|tx| tx.run_action(order::MODEL, action, &[id], &args));
            assert!(tried.is_err(), "{action}");
        }
        Ok(())
    })?;
    shop.end()
}

#[test]
fn only_a_manager_sees_the_profit() -> Res<()> {
    let Two { mut shop, id, .. } = two()?;
    let people = shop.people;
    let own = shop.system(|tx| line_of(tx, id, 0))?;
    for (user, sees) in [
        (people.ann, false),
        (people.all, false),
        (people.clerk, false),
        (people.boss, true),
    ] {
        shop.as_user(user, |tx| {
            for (model, id, name) in [
                (order::MODEL, id, "margin"),
                (order::MODEL, id, "margin_percent"),
                (order::MODEL, id, "book_margin"),
                (line::MODEL, own, "margin"),
                (line::MODEL, own, "unit_cost"),
            ] {
                let seen = tx.attempt(|tx| tx.dec(model, id, name));
                assert_eq!(seen.is_ok(), sees, "{model}.{name}");
            }
            let leak = field("margin").gt(0);
            assert_eq!(tx.attempt(|tx| tx.count(order::MODEL, leak)).is_ok(), sees);
            Ok(())
        })?;
    }
    shop.end()
}

#[test]
fn a_seller_does_not_choose_for_others_what_they_must_not_see() -> Res<()> {
    let Two {
        mut shop,
        customer,
        help,
        ..
    } = two()?;
    let people = shop.people;
    let theirs = shop.as_user(people.ben, |tx| quote(tx, customer, &[(help, 1)]))?;
    let row = vals! { "order_id" => theirs, "product_id" => help, "quantity" => 7 };
    let tried = shop
        .db
        .run(&Ctx::user(people.ann), |tx| tx.create(line::MODEL, row));
    assert!(matches!(tried, Err(Error::Access(_))), "{tried:?}");
    shop.end()
}
