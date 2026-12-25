use super::{account_of, ago};
use crate::entry;
use app_base::partner;
use mbase::{Dec, Res};
use mkernel::*;

/// Those who send a bill every month.
pub(super) struct Partners {
    pub landlord: i64,
    pub telephone: i64,
    pub tax_office: i64,
}

pub(super) fn partners(tx: &mut Tx) -> Res<Partners> {
    let mut made = |name: &str, email: &str| {
        let vals =
            vals! { "name" => name, "type" => "company", "email" => email, "is_vendor" => true };
        tx.create(partner::MODEL, vals)
    };
    Ok(Partners {
        landlord: made("너른마당모의빌딩", "office@building.example")?,
        telephone: made("주식회사 가상통신", "bill@telephone.example")?,
        tax_office: made("느티나무모의세무회계", "hello@taxoffice.example")?,
    })
}

/// What the company had when it began to work with the program.
pub(super) fn opening(tx: &mut Tx) -> Res<()> {
    let rows = [
        ("1010", 350_000),
        ("1020", 42_000_000),
        ("1510", 8_400_000),
        ("1610", 20_000_000),
        ("2510", -15_000_000),
        ("3010", -50_000_000),
        ("3510", -5_750_000),
    ];
    let vals = vals! { "date" => ago(tx, 56)?, "ref" => "기초 잔액" };
    write(tx, vals, &rows, "기초 잔액")
}

/// Wages with what is kept back for taxes and insurance, and that is handed on in the next month.
pub(super) fn wages(tx: &mut Tx) -> Res<()> {
    let pay = [
        ("6010", 2_900_000),
        ("2040", -317_000),
        ("1020", -2_583_000),
    ];
    let hand_on = [("2040", 317_000), ("1020", -317_000)];
    let team = [("6030", 186_000), ("1010", -186_000)];
    for (days_ago, rows, words) in [
        (48, pay.as_slice(), "직원 급여"),
        (39, hand_on.as_slice(), "원천세와 보험료 납부"),
        (22, team.as_slice(), "회식"),
        (18, pay.as_slice(), "직원 급여"),
        (9, hand_on.as_slice(), "원천세와 보험료 납부"),
    ] {
        let vals = vals! { "date" => ago(tx, days_ago)?, "ref" => words };
        write(tx, vals, rows, words)?;
    }
    Ok(())
}

/// Accounts with debits above zero and credits below.
fn write(tx: &mut Tx, vals: Vals, rows: &[(&str, i32)], words: &str) -> Res<()> {
    let mut lines = Vec::new();
    for (code, balance) in rows {
        let (debit, credit) = entry::sides(Dec::from(*balance))?;
        lines.push(vals! {
            "account_id" => account_of(tx, code)?,
            "name" => words,
            "debit" => debit,
            "credit" => credit,
        });
    }
    entry::create_posted(tx, vals, lines)?;
    Ok(())
}
