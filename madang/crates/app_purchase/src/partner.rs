//! What a vendor is to us: the currency of its orders, and the orders themselves.

use crate::{USER, order, refuse};
use app_base::partner::MODEL;
use app_base::{currency, vendor};
use mbase::{Dec, Res};
use mkernel::*;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .field(
            "purchase_currency_id",
            many2one("매입 통화", currency::MODEL)
                .on_delete_restrict()
                .help("비워 두면 이 공급처의 가격에 적힌 통화를 씁니다."),
        )
        .field("purchase_ids", one2many("발주", order::MODEL, "partner_id"))
        .field(
            "open_purchases",
            money("진행 중인 발주", "book_currency_id")
                .compute(open_purchases, &["book_currency_id"])
                .groups(&[USER]),
        )
        .action(
            Action::new("show_purchases", "발주 내역", show_purchases)
                .visible_when(
                    field("is_vendor")
                        .eq(true)
                        .and(field("parent_id").is_empty()),
                )
                .groups(&[USER])
                .read_only(),
        )
        .done()
}

/// The currency in which this vendor sells: what was noted, or that of its prices, or our own.
pub(crate) fn currency_of(tx: &mut Tx, partner: i64) -> Res<Option<i64>> {
    tx.sudo(|tx| {
        let noted = tx.link(MODEL, partner, "commercial_id.purchase_currency_id")?;
        if noted.is_some() {
            return Ok(noted);
        }
        let top = tx.link(MODEL, partner, "commercial_id")?;
        let own = field("partner_id.commercial_id").eq(top);
        match tx.find(vendor::MODEL, own)? {
            Some(price) => tx.link(vendor::MODEL, price, "currency_id"),
            None => currency::of_company(tx).map(Some),
        }
    })
}

fn open_purchases(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let company = tx.company();
    let open = field("partner_id")
        .is_in(ids.to_vec())
        .and(field("company_id").eq(company))
        .and(order::is_open());
    let groups = tx.group(order::MODEL, open, &["partner_id"], &["book_total"])?;
    for id in ids {
        let mut sum = Dec::ZERO;
        for group in &groups {
            if group.keys.first().and_then(|key| key.as_ref_id()) == Some(*id) {
                sum = group.sums.first().copied().unwrap_or(Dec::ZERO);
            }
        }
        tx.assign(MODEL, *id, "open_purchases", sum)?;
    }
    Ok(())
}

fn show_purchases(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let [id] = ids else {
        return Err(refuse("한 공급처씩 열어 주십시오."));
    };
    Ok(Outcome::OpenList {
        model: order::MODEL.to_string(),
        domain: field("partner_id").eq(*id),
        title: format!("{} 발주", tx.label(MODEL, *id)?),
    })
}
