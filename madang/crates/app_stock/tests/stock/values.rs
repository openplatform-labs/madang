use crate::setup::{dec, empty, line, planned, product, received, refused, step};
use app_stock::transfer::Kind;
use app_stock::{complete, returns, value};
use mbase::{Dec, Res};
use mkernel::*;

/// Quantity, value and average cost.
fn worth(tx: &mut Tx, product: i64) -> Res<[String; 3]> {
    let company = tx.xid("base.company")?;
    let stock = value::stock_of(tx, product, company)?;
    Ok([stock.quantity, stock.value, stock.cost].map(|number| number.to_string()))
}

/// Kind, amount and correction of the entry of a transfer with one line.
fn entry(tx: &mut Tx, transfer: i64) -> Res<[String; 3]> {
    let entries = tx.links("stock.transfer", transfer, "value_ids")?;
    let [id] = entries.as_slice() else {
        return Ok([
            format!("{} entries", entries.len()),
            String::new(),
            String::new(),
        ]);
    };
    Ok([
        tx.text("stock.value", *id, "kind")?,
        tx.dec("stock.value", *id, "amount")?.to_string(),
        tx.dec("stock.value", *id, "correction")?.to_string(),
    ])
}

fn ship(tx: &mut Tx, product: i64, quantity: &str) -> Res<i64> {
    let transfer = planned(tx, Kind::Out, &[(product, quantity)])?;
    let today = tx.today();
    complete::complete(tx, transfer, today)?;
    Ok(transfer)
}

fn send_back(tx: &mut Tx, transfer: i64, quantity: &str) -> Res<i64> {
    let sent = line(tx, transfer)?;
    let back = returns::create(tx, transfer, &[(sent, dec(quantity)?)])?;
    let today = tx.today();
    complete::complete(tx, back, today)?;
    Ok(back)
}

#[test]
fn the_average_moves_with_what_comes() -> Res<()> {
    let mut db = empty()?;
    let paper = step(&mut db, |tx| product(tx, "종이", "90"))?;
    step(&mut db, |tx| received(tx, &[(paper, "10", "100")]))?;
    step(&mut db, |tx| received(tx, &[(paper, "5", "130")]))?;
    let sale = step(&mut db, |tx| {
        assert_eq!(worth(tx, paper)?, ["15", "1650", "110"]);
        assert_eq!(tx.dec("product.product", paper, "cost")?, dec("110")?);
        ship(tx, paper, "4")
    })?;
    step(&mut db, |tx| {
        assert_eq!(entry(tx, sale)?, ["customer", "-440", "0"]);
        received(tx, &[(paper, "11", "150")])?;
        assert_eq!(worth(tx, paper)?, ["22", "2860", "130"]);
        // It comes back for what it was worth when it went, not for what it would be worth today.
        let back = send_back(tx, sale, "4")?;
        assert_eq!(entry(tx, back)?, ["customer", "440", "0"]);
        assert_eq!(worth(tx, paper)?[..2], ["26", "3300"]);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn parts_that_go_back_add_up_to_the_whole() -> Res<()> {
    let mut db = empty()?;
    let paper = step(&mut db, |tx| product(tx, "종이", "0"))?;
    // Three for 100 won.
    let arrival = step(&mut db, |tx| received(tx, &[(paper, "3", "33.333333")]))?;
    let sale = step(&mut db, |tx| {
        assert_eq!(worth(tx, paper)?[..2], ["3", "100"]);
        ship(tx, paper, "3")
    })?;
    let mut sum = Dec::ZERO;
    for _ in 0..3 {
        let back = step(&mut db, |tx| send_back(tx, sale, "1"))?;
        sum = step(&mut db, |tx| sum.add(dec(&entry(tx, back)?[1])?))?;
    }
    assert_eq!(sum, dec("100")?);
    assert_eq!(
        refused(&mut db, |tx| send_back(tx, sale, "1"))?,
        "'종이'은(는) 0까지 반품할 수 있습니다."
    );
    // The vendor takes them for what we have paid, whatever others have cost since.
    step(&mut db, |tx| received(tx, &[(paper, "3", "70")]))?;
    step(&mut db, |tx| {
        assert_eq!(worth(tx, paper)?[..2], ["6", "310"]);
        let back = send_back(tx, arrival, "3")?;
        assert_eq!(entry(tx, back)?, ["supplier", "-100", "55"]);
        assert_eq!(worth(tx, paper)?[..2], ["3", "155"]);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn what_went_before_it_came_is_corrected() -> Res<()> {
    let mut db = empty()?;
    let paper = step(&mut db, |tx| product(tx, "종이", "100"))?;
    let words = refused(&mut db, |tx| ship(tx, paper, "5"))?;
    assert_eq!(words, "'종이': 5 개 모자랍니다(0 개 있음).");
    step(&mut db, |tx| {
        let company = tx.xid("base.company")?;
        tx.set("res.company", company, "allows_negative", true)
    })?;
    step(&mut db, |tx| {
        ship(tx, paper, "5")?;
        assert_eq!(worth(tx, paper)?, ["-5", "-500", "100"]);
        Ok(())
    })?;
    // They really cost 120, which the five that are gone have to bear.
    let arrival = step(&mut db, |tx| received(tx, &[(paper, "8", "120")]))?;
    step(&mut db, |tx| {
        assert_eq!(entry(tx, arrival)?, ["supplier", "960", "100"]);
        assert_eq!(worth(tx, paper)?, ["3", "360", "120"]);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn a_new_cost_changes_the_value() -> Res<()> {
    let mut db = empty()?;
    let paper = step(&mut db, |tx| product(tx, "종이", "100"))?;
    step(&mut db, |tx| received(tx, &[(paper, "4", "100")]))?;
    let words = refused(&mut db, |tx| tx.set("product.product", paper, "cost", 80))?;
    assert!(words.contains("원가"), "{words}");
    step(&mut db, |tx| {
        let company = tx.xid("base.company")?;
        let today = tx.today();
        tx.in_company(Some(company), |tx| {
            value::revalue(tx, paper, dec("80")?, today, "빛바램")?;
            assert_eq!(worth(tx, paper)?, ["4", "320", "80"]);
            assert_eq!(value::value_at(tx, today)?, dec("320")?);
            assert_eq!(value::value_at(tx, today.add_days(-1)?)?, Dec::ZERO);
            Ok(())
        })
    })?;
    db.audit()
}
