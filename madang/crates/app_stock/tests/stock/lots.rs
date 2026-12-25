use crate::setup::{dec, empty, line, planned, refused, state, step, tracked};
use app_stock::complete::{self, Entry, Rest};
use app_stock::transfer::Kind;
use app_stock::{lot, moves, returns};
use mbase::{Dec, Res};
use mkernel::*;

fn go(tx: &mut Tx, transfer: i64, quantity: &str, lots: &[(&str, &str)]) -> Res<Option<i64>> {
    let mut named = Vec::new();
    for (name, quantity) in lots {
        named.push((name.to_string(), dec(quantity)?));
    }
    let entry = Entry {
        move_id: line(tx, transfer)?,
        quantity: dec(quantity)?,
        lots: named,
    };
    let today = tx.today();
    complete::complete_with(tx, transfer, &[entry], Rest::Later, today)
}

/// The lots that a transfer has set aside or moved.
fn used(tx: &mut Tx, transfer: i64, what: &str) -> Res<Vec<(String, String)>> {
    let mut used = Vec::new();
    for id in tx.links("stock.transfer", transfer, "line_ids")? {
        let name = tx.text("stock.move.line", id, "lot_id.name")?;
        used.push((name, tx.dec("stock.move.line", id, what)?.to_string()));
    }
    used.sort();
    Ok(used)
}

fn pairs(all: &[(&str, &str)]) -> Vec<(String, String)> {
    let pair = |(name, quantity): &(&str, &str)| (name.to_string(), quantity.to_string());
    all.iter().map(pair).collect()
}

#[test]
fn lots_come_go_and_come_back() -> Res<()> {
    let mut db = empty()?;
    let ink = step(&mut db, |tx| tracked(tx, "잉크", "lot"))?;
    let arrival = step(&mut db, |tx| planned(tx, Kind::In, &[(ink, "10")]))?;
    assert_eq!(
        refused(&mut db, |tx| go(tx, arrival, "10", &[]))?,
        "'잉크'의 로트·일련번호를 적으십시오."
    );
    assert!(refused(&mut db, |tx| go(tx, arrival, "10", &[("가", "4")]))?.contains("10"));
    step(&mut db, |tx| {
        go(tx, arrival, "10", &[("가", "4"), ("나", "6")])
    })?;
    // The oldest first, and only as much as is needed of the next.
    let sale = step(&mut db, |tx| planned(tx, Kind::Out, &[(ink, "5")]))?;
    step(&mut db, |tx| {
        assert_eq!(
            used(tx, sale, "reserved")?,
            pairs(&[("가", "4"), ("나", "1")])
        );
        Ok(())
    })?;
    // The hand has taken others than were set aside.
    step(&mut db, |tx| go(tx, sale, "5", &[("가", "2"), ("나", "3")]))?;
    let sent = step(&mut db, |tx| {
        assert_eq!(used(tx, sale, "done")?, pairs(&[("가", "2"), ("나", "3")]));
        line(tx, sale)
    })?;
    // What comes back is what went, without that anybody writes it.
    let back = step(&mut db, |tx| {
        returns::create(tx, sale, &[(sent, dec("4")?)])
    })?;
    step(&mut db, |tx| {
        let today = tx.today();
        complete::complete(tx, back, today)?;
        assert_eq!(used(tx, back, "done")?, pairs(&[("가", "2"), ("나", "2")]));
        let company = tx.xid("base.company")?;
        let own = lot::find(tx, ink, company, "나")?.unwrap_or(0);
        assert_eq!(tx.dec("stock.lot", own, "quantity")?, dec("5")?);
        Ok(())
    })?;
    db.audit()
}

/// The customer can't send back what it never had, also if the number of pieces is right.
#[test]
fn only_the_lots_that_went_come_back() -> Res<()> {
    let mut db = empty()?;
    let ink = step(&mut db, |tx| tracked(tx, "잉크", "lot"))?;
    let sale = step(&mut db, |tx| {
        let arrival = planned(tx, Kind::In, &[(ink, "10")])?;
        go(tx, arrival, "10", &[("가", "4"), ("나", "6")])?;
        planned(tx, Kind::Out, &[(ink, "5")])
    })?;
    step(&mut db, |tx| go(tx, sale, "5", &[("가", "2"), ("나", "3")]))?;
    let back = |tx: &mut Tx| {
        let sent = line(tx, sale)?;
        returns::create(tx, sale, &[(sent, dec("3")?)])
    };
    for (lots, named) in [
        (&[("가", "3")][..], "가"),
        (&[("가", "2"), ("다", "1")][..], "다"),
    ] {
        let words = refused(&mut db, |tx| {
            let back = back(tx)?;
            go(tx, back, "3", lots)
        })?;
        assert!(words.contains(named) && words.contains("반품"), "{words}");
    }
    step(&mut db, |tx| {
        let back = back(tx)?;
        go(tx, back, "3", &[("가", "2"), ("나", "1")])
    })?;
    // Over several returns too.
    let words = refused(&mut db, |tx| {
        let sent = line(tx, sale)?;
        let back = returns::create(tx, sale, &[(sent, dec("2")?)])?;
        go(tx, back, "2", &[("가", "1"), ("나", "1")])
    })?;
    assert!(words.contains("가"), "{words}");
    db.audit()
}

#[test]
fn a_serial_number_is_one_piece() -> Res<()> {
    let mut db = empty()?;
    let printer = step(&mut db, |tx| tracked(tx, "프린터", "serial"))?;
    let arrival = step(&mut db, |tx| planned(tx, Kind::In, &[(printer, "3")]))?;
    assert_eq!(
        refused(&mut db, |tx| {
            let today = tx.today();
            complete::complete(tx, arrival, today)
        })?,
        "'프린터'의 로트·일련번호를 적으십시오."
    );
    for (lots, words) in [
        (&[("S1", "2"), ("S2", "1")][..], "S1"),
        (&[("S1", "1"), ("S1", "1"), ("S2", "1")][..], "두 번"),
    ] {
        let text = refused(&mut db, |tx| go(tx, arrival, "3", lots))?;
        assert!(text.contains(words), "{text}");
    }
    let all = [("S1", "1"), ("S2", "1"), ("S3", "1")];
    step(&mut db, |tx| go(tx, arrival, "3", &all))?;
    let again = step(&mut db, |tx| planned(tx, Kind::In, &[(printer, "1")]))?;
    assert_eq!(
        refused(&mut db, |tx| go(tx, again, "1", &[("S2", "1")]))?,
        "일련번호 'S2'은(는) 이미 재고에 있습니다."
    );
    // One that has left may come again.
    let sale = step(&mut db, |tx| planned(tx, Kind::Out, &[(printer, "1")]))?;
    step(&mut db, |tx| go(tx, sale, "1", &[("S2", "1")]))?;
    step(&mut db, |tx| go(tx, again, "1", &[("S2", "1")]))?;
    assert!(
        refused(&mut db, |tx| {
            let sale = planned(tx, Kind::Out, &[(printer, "1")])?;
            go(tx, sale, "1", &[("S9", "1")])
        })?
        .contains("S9")
    );
    db.audit()
}

#[test]
fn a_reservation_moves_when_its_lot_is_taken() -> Res<()> {
    let mut db = empty()?;
    let printer = step(&mut db, |tx| tracked(tx, "프린터", "serial"))?;
    let arrival = step(&mut db, |tx| planned(tx, Kind::In, &[(printer, "2")]))?;
    step(&mut db, |tx| {
        go(tx, arrival, "2", &[("S1", "1"), ("S2", "1")])
    })?;
    let first = step(&mut db, |tx| planned(tx, Kind::Out, &[(printer, "1")]))?;
    let second = step(&mut db, |tx| planned(tx, Kind::Out, &[(printer, "1")]))?;
    // The second customer is here already, and the piece in our hand was meant for the first.
    step(&mut db, |tx| go(tx, second, "1", &[("S1", "1")]))?;
    step(&mut db, |tx| {
        assert_eq!(state(tx, first)?, "ready");
        assert_eq!(used(tx, first, "reserved")?, pairs(&[("S2", "1")]));
        let id = line(tx, first)?;
        assert_eq!(tx.dec(moves::MODEL, id, "reserved")?, Dec::ONE);
        Ok(())
    })?;
    db.audit()
}
