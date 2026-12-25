use super::general::Partners;
use super::{account_of, ago, item, pay, post, term};
use crate::entry::Kind;
use crate::invoice;
use app_base::{demo, partner};
use mbase::Res;
use mkernel::*;

pub(super) fn build(tx: &mut Tx, partners: &Partners) -> Res<()> {
    let month_end = term(tx, "next_month_end")?;
    for code in ["DV01", "DV02", "DV03"] {
        let vendor = demo::partner(tx, code)?;
        tx.set(partner::MODEL, vendor, "vendor_term_id", month_end)?;
    }
    let printer = demo::partner(tx, "DV03")?;
    let paper = demo::partner(tx, "DV01")?;
    // Days ago, vendor, number of the bill, what, how much, account, when it was paid.
    let bills = [
        (
            55,
            partners.landlord,
            "R-10",
            "사무실 임차료",
            900_000,
            "6100",
            Some(50),
        ),
        (
            52,
            printer,
            "모의-2210",
            "인쇄 외주",
            420_000,
            "6180",
            Some(24),
        ),
        (
            44,
            partners.telephone,
            "T-88120",
            "인터넷과 전화",
            98_000,
            "6060",
            Some(34),
        ),
        (
            38,
            partners.tax_office,
            "10월",
            "기장료",
            150_000,
            "6160",
            Some(33),
        ),
        (27, paper, "종-3307", "전시용 견본지", 265_000, "6170", None),
        (
            25,
            partners.landlord,
            "R-11",
            "사무실 임차료",
            900_000,
            "6100",
            Some(20),
        ),
        (17, printer, "모의-2391", "인쇄 외주", 610_000, "6180", None),
        (
            14,
            partners.telephone,
            "T-90377",
            "인터넷과 전화",
            101_000,
            "6060",
            Some(4),
        ),
        (
            8,
            partners.tax_office,
            "11월",
            "기장료",
            150_000,
            "6160",
            None,
        ),
    ];
    for (days_ago, vendor, number, name, price, account, paid) in bills {
        let vals = vals! {
            "partner_id" => vendor,
            "invoice_date" => ago(tx, days_ago)?,
            "ref" => number,
        };
        let account = account_of(tx, account)?;
        let items = vec![item(name, 1, price).set("account_id", account)];
        let bill = post(tx, Kind::PurchaseBill, vals, items)?;
        if let Some(paid) = paid {
            pay(tx, bill, vals! { "date" => ago(tx, paid)? })?;
        }
    }
    from_abroad(tx)?;
    let vals = vals! {
        "partner_id" => demo::partner(tx, "DV02")?,
        "invoice_date" => ago(tx, 1)?,
        "ref" => "반-0119",
    };
    let account = account_of(tx, "6150")?;
    let items = vec![item("사무실 소모품", 1, 74_500).set("account_id", account)];
    invoice::create(tx, Kind::PurchaseBill, vals, items)?;
    Ok(())
}

/// Paid when the dollar had another rate, so there is an exchange difference.
fn from_abroad(tx: &mut Tx) -> Res<()> {
    let account = account_of(tx, "6160")?;
    let vals = vals! {
        "partner_id" => demo::partner(tx, "DV04")?,
        "invoice_date" => ago(tx, 41)?,
        "currency_id" => tx.xid("base.currency/USD")?,
        "ref" => "PSM-0417",
    };
    let items = vec![item("Label software, yearly license", 1, 360).set("account_id", account)];
    let bill = post(tx, Kind::PurchaseBill, vals, items)?;
    pay(tx, bill, vals! { "date" => ago(tx, 12)? })
}
