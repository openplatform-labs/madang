//! Who may do what.

use crate::setup::*;
use app_account::entry::{Kind, MODEL};
use app_account::{MANAGER, READER, USER, account as accounts, payment, settings};
use mbase::{Error, Res};
use mkernel::*;

fn person(tx: &mut Tx, login: &str, group: &str) -> Res<i64> {
    let group = tx.find("res.groups", field("code").eq(group))?;
    let vals = vals! {
        "name" => login, "login" => login, "password" => "x",
        "group_ids" => vec![group.unwrap()],
    };
    tx.create("res.users", vals)
}

fn denied<T: std::fmt::Debug>(result: Res<T>) {
    assert!(matches!(result, Err(Error::Access(_))), "{result:?}");
}

struct Staff {
    clerk: i64,
    reader: i64,
    accountant: i64,
    manager: i64,
    partner: i64,
    invoice: i64,
}

fn office() -> Res<(Db, Staff)> {
    let mut db = books()?;
    let staff = db.run(&Ctx::system(), |tx| {
        let partner = partner(tx, "가온상사")?;
        Ok(Staff {
            clerk: person(tx, "clerk", app_base::USER)?,
            reader: person(tx, "reader", READER)?,
            accountant: person(tx, "accountant", USER)?,
            manager: person(tx, "manager", MANAGER)?,
            partner,
            invoice: posted(tx, Kind::SaleInvoice, partner, "2026-11-01", "1000")?,
        })
    })?;
    Ok((db, staff))
}

#[test]
fn the_books_are_open_to_those_who_need_them() -> Res<()> {
    let (mut db, staff) = office()?;
    let count = |tx: &mut Tx| tx.count(MODEL, Domain::All);
    denied(db.run(&Ctx::user(staff.clerk), count));
    let owed = |tx: &mut Tx| tx.dec("res.partner", staff.partner, "receivable");
    denied(db.run(&Ctx::user(staff.clerk), owed));
    // Whoever writes an order has to choose a tax.
    let taxes = db.run(&Ctx::user(staff.clerk), |tx| {
        tx.count("account.tax", Domain::All)
    })?;
    assert_eq!(taxes, 8);
    db.run(&Ctx::user(staff.reader), |tx| {
        assert_eq!(count(tx)?, 1);
        assert_eq!(owed(tx)?, dec("1100"));
        let result =
            tx.attempt(|tx| draft(tx, Kind::SaleInvoice, staff.partner, "2026-11-01", vec![]));
        drop(result);
        Ok(())
    })?;
    for (action, args) in [
        ("pay", vals! {}),
        ("reset", vals! {}),
        ("reverse", vals! {}),
    ] {
        let result = db.run(&Ctx::user(staff.reader), |tx| {
            tx.run_action(MODEL, action, &[staff.invoice], &args)
        });
        denied(result);
    }
    db.audit()
}

#[test]
fn an_accountant_writes_entries_and_the_manager_the_rules() -> Res<()> {
    let (mut db, staff) = office()?;
    db.run(&Ctx::user(staff.accountant), |tx| {
        let vals = vals! {
            "kind" => "purchase_bill",
            "partner_id" => staff.partner,
            "invoice_date" => day("2026-11-02"),
            "item_ids" => vec![Cmd::Create(item("소모품", "1", "500"))],
        };
        let id = tx.create(MODEL, vals)?;
        tx.run_action(MODEL, "post", &[id], &vals! {})?;
        tx.run_action(MODEL, "pay", &[id, staff.invoice], &vals! {})?;
        assert_eq!(standing(tx, id)?.3, "paid");
        assert_eq!(tx.count(payment::MODEL, Domain::All)?, 2);
        Ok(())
    })?;
    let own = db.run(&Ctx::system(), |tx| {
        let company = tx.company().unwrap();
        settings::of(tx, company)
    })?;
    let close = |tx: &mut Tx| tx.set(settings::MODEL, own, "lock_date", day("2026-10-31"));
    denied(db.run(&Ctx::user(staff.accountant), close));
    db.run(&Ctx::user(staff.manager), close)?;
    let add = |tx: &mut Tx| {
        let vals = vals! { "code" => "6200", "name" => "도서비", "type" => "expense" };
        tx.create(accounts::MODEL, vals)
    };
    denied(db.run(&Ctx::user(staff.accountant), add));
    db.run(&Ctx::user(staff.manager), add)?;
    db.audit()
}

/// Matches and what is computed of an entry are written by the program alone.
#[test]
fn nobody_writes_what_the_program_writes() -> Res<()> {
    let (mut db, staff) = office()?;
    for (name, value) in [
        ("state", Value::from("draft")),
        ("name", Value::from("SI/2026/00002")),
        ("payment_state", Value::from("paid")),
    ] {
        let result = db.run(&Ctx::user(staff.manager), |tx| {
            tx.set(MODEL, staff.invoice, name, value)
        });
        assert!(result.is_err(), "{name}");
    }
    let made = db.run(&Ctx::user(staff.manager), |tx| {
        tx.create("account.match", vals! { "date" => day("2026-11-01") })
    });
    denied(made);
    Ok(())
}

#[test]
fn the_books_of_another_company_are_not_there() -> Res<()> {
    let (mut db, staff) = office()?;
    let (there, theirs) = db.run(&Ctx::system(), |tx| {
        let there = tx.create("res.company", vals! { "name" => "둘째가게" })?;
        let id = tx.in_company(Some(there), |tx| {
            posted(tx, Kind::SaleInvoice, staff.partner, "2026-11-01", "1000")
        })?;
        Ok((there, id))
    })?;
    db.run(&Ctx::user(staff.manager), |tx| {
        assert_eq!(tx.search(MODEL, Domain::All)?, [staff.invoice]);
        assert!(!tx.may_record(MODEL, theirs, Access::Read)?);
        assert_eq!(
            tx.count("account.journal", field("company_id").eq(there))?,
            0
        );
        assert_eq!(tx.count(settings::MODEL, Domain::All)?, 1);
        Ok(())
    })?;
    // Money of one company never settles an invoice of the other.
    db.run(&Ctx::system(), |tx| {
        let refund = posted(tx, Kind::SaleRefund, staff.partner, "2026-11-01", "1000")?;
        let debit = receivable(tx, theirs)?;
        let credit = receivable(tx, refund)?;
        let result = tx.attempt(|tx| app_account::matching::pair(tx, debit, credit, None));
        assert!(!refusal(result).starts_with("not refused"));
        Ok(())
    })
}
