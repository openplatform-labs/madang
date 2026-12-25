//! Quotations that come from a chance.

use crate::setup::*;
use app_crm::lead;
use app_sale::order;
use mbase::Res;
use mkernel::*;

/// A chance of ann with a quotation over 30,000 without taxes.
fn chance(shop: &mut Shop) -> Res<(i64, i64)> {
    let ann = shop.people.ann;
    let (customer, help) =
        shop.system(|tx| Ok((partner(tx, "모의상사")?, service(tx, "상담", "10000")?)))?;
    shop.as_user(ann, |tx| {
        let vals = vals! { "name" => "사무실 이전", "partner_id" => customer };
        let chance = tx.create(lead::MODEL, vals)?;
        let made = tx.run_action(lead::MODEL, "quote", &[chance], &vals! {})?;
        assert!(matches!(made, Outcome::Open { .. }), "{made:?}");
        let id = tx.links(lead::MODEL, chance, "order_ids")?[0];
        assert_eq!(tx.link(order::MODEL, id, "partner_id")?, Some(customer));
        let row = vals! { "product_id" => help, "quantity" => 3 };
        tx.set(order::MODEL, id, "line_ids", vec![Cmd::Create(row)])?;
        Ok((chance, id))
    })
}

fn asked(outcome: Outcome) -> String {
    match outcome {
        Outcome::Dialog { name, .. } => name,
        other => format!("{other:?}"),
    }
}

#[test]
fn a_confirmed_quotation_can_win_its_chance() -> Res<()> {
    let mut shop = Shop::new()?;
    let ann = shop.people.ann;
    let (chance, id) = chance(&mut shop)?;
    shop.as_user(ann, |tx| {
        assert_eq!(asked(press(tx, id, "confirm")?), "sale.confirm_win");
        assert_eq!(tx.text(order::MODEL, id, "state")?, "draft");
        let yes = vals! { "asked" => true, "win" => true };
        tx.run_action(order::MODEL, "confirm", &[id], &yes)?;
        assert_eq!(tx.text(order::MODEL, id, "state")?, "confirmed");
        assert_eq!(tx.text(lead::MODEL, chance, "state")?, "won");
        assert_eq!(
            tx.dec(lead::MODEL, chance, "expected_revenue")?,
            dec("30000")
        );
        Ok(())
    })?;
    shop.end()
}

#[test]
fn an_expired_quotation_is_confirmed_after_a_question() -> Res<()> {
    let mut shop = Shop::new()?;
    let ann = shop.people.ann;
    let (chance, id) = chance(&mut shop)?;
    shop.as_user(ann, |tx| {
        let vals = vals! { "date" => day("2026-10-01"), "valid_until" => day("2026-10-31") };
        tx.write(order::MODEL, &[id], vals)?;
        assert_eq!(asked(press(tx, id, "confirm")?), "sale.confirm_late_win");
        let no = vals! { "asked" => true, "win" => false };
        tx.run_action(order::MODEL, "confirm", &[id], &no)?;
        assert_eq!(tx.text(order::MODEL, id, "state")?, "confirmed");
        assert_eq!(tx.text(lead::MODEL, chance, "state")?, "open");
        // The chance is not there for a quotation that was written without one.
        let copy = tx.copy(order::MODEL, id, vals! { "lead_id" => Value::Null })?;
        let old = vals! { "date" => day("2026-10-01"), "valid_until" => day("2026-10-31") };
        tx.write(order::MODEL, &[copy], old)?;
        assert_eq!(asked(press(tx, copy, "confirm")?), "sale.confirm_late");
        Ok(())
    })?;
    shop.end()
}

#[test]
fn merged_chances_keep_all_their_quotations() -> Res<()> {
    let mut shop = Shop::new()?;
    let boss = shop.people.boss;
    let (first, one) = chance(&mut shop)?;
    let (second, two) = chance(&mut shop)?;
    shop.as_user(boss, |tx| {
        let args = vals! { "stays" => first, "others" => vec![second] };
        tx.run_action(lead::MODEL, "merge", &[first], &args)?;
        let mut kept = tx.links(lead::MODEL, first, "order_ids")?;
        kept.sort_unstable();
        assert_eq!(kept, vec![one, two]);
        Ok(())
    })?;
    shop.end()
}
