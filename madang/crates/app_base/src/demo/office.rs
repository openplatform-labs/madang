//! Our own company, its people and the rates that it noted.

use super::partners::business_number;
use crate::{PARTNER_MANAGER, PRODUCT_MANAGER, USER, company, currency, user};
use mbase::{Dec, Res};
use mkernel::*;

/// Login, name, groups. The names say what they do. Later modules add their own groups.
const PEOPLE: &[(&str, &str, &[&str])] = &[
    ("director", "나대표", &[USER]),
    ("sales", "김영업", &[USER, PARTNER_MANAGER]),
    (
        "purchase",
        "이구매",
        &[USER, PARTNER_MANAGER, PRODUCT_MANAGER],
    ),
    ("stock", "박창고", &[USER]),
    ("account", "최회계", &[USER, PARTNER_MANAGER]),
];

/// Code, and how many won its published units cost so many days ago.
const RATES: &[(&str, i32, &str)] = &[
    ("USD", 60, "1391.5"),
    ("USD", 30, "1384.2"),
    ("USD", 7, "1378.9"),
    ("JPY", 60, "914.3"),
    ("JPY", 30, "920.55"),
    ("JPY", 7, "917.8"),
    ("CNY", 60, "192.4"),
    ("CNY", 30, "191.1"),
    ("CNY", 7, "190.65"),
];

pub(super) fn build(tx: &mut Tx) -> Res<()> {
    let own = tx.xid("base.company")?;
    let vals = vals! {
        "name" => "모의상사 주식회사",
        "business_number" => business_number(81, 1)?,
        "representative" => "나대표",
        "business_type" => "도매 및 소매업",
        "business_item" => "사무용품, 포장재",
        "zip" => "00100",
        "state_id" => tx.xid("base.state/KR-11")?,
        "city" => "가상구",
        "street" => "모의로 100",
        "street2" => "3층",
        "phone" => "02-0000-1000",
        "email" => "hello@mosang.example",
        "website" => "www.mosang.example",
    };
    tx.write(company::MODEL, &[own], vals)?;
    for (login, name, groups) in PEOPLE {
        let vals = vals! {
            "name" => *name,
            "login" => *login,
            "email" => format!("{login}@mosang.example"),
        };
        let person = tx.create(user::MODEL, vals)?;
        user::add_groups(tx, person, groups)?;
    }
    for (code, days, value) in RATES {
        let foreign = tx.xid(&format!("base.currency/{code}"))?;
        tx.set(currency::MODEL, foreign, "active", true)?;
        let vals = vals! {
            "currency_id" => foreign,
            "date" => tx.today().add_days(0i32.saturating_sub(*days))?,
            "value" => Dec::parse(value)?,
        };
        tx.create(currency::RATES, vals)?;
    }
    Ok(())
}
