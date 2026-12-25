//! The demos of the modules below make entries of their own as soon as this module is there. What is left to do is what
//! an accountant would do after the first count.

use app_account::category::{Purpose, account_for};
use app_account::{account, entry};
use app_stock::{count, value};
use mbase::{Dec, Res};
use mkernel::*;
use std::collections::BTreeMap;

use crate::{must, side};

/// Fills a new installation once, after the demos of the stock and the accounts.
pub fn load(tx: &mut Tx) -> Res<()> {
    app_stock::demo::load(tx)?;
    app_account::demo::load(tx)?;
    tx.seed_once("valuation.demo", first_count)
}

/// What the company had in its warehouse from the beginning is no profit of these weeks.
fn first_count(tx: &mut Tx) -> Res<()> {
    let counts = tx.search(count::MODEL, field("note").eq("시작 재고"))?;
    let mut moves = Vec::new();
    for count in counts {
        moves.extend(tx.link(count::MODEL, count, "move_id")?);
    }
    let own = field("move_id").is_in(moves);
    let rows = tx.page(value::MODEL, &Query::new(own).order("date, id"))?;
    let Some(first) = rows.first() else {
        return Ok(());
    };
    let date = must(tx.date(value::MODEL, *first, "date")?, "날짜")?;
    let mut sums: BTreeMap<i64, Dec> = BTreeMap::new();
    let mut all = Dec::ZERO;
    for row in rows {
        let product = must(tx.link(value::MODEL, row, "product_id")?, "상품")?;
        let account = account_for(tx, product, Purpose::CountGap)?;
        let amount = tx.dec(value::MODEL, row, "amount")?;
        let sum = sums.entry(account).or_default();
        *sum = sum.add(amount)?;
        all = all.add(amount)?;
    }
    let name = "시작 재고";
    let retained = tx.find(account::MODEL, field("type").eq("retained"))?;
    let mut lines = vec![side(must(retained, "이월이익잉여금")?, all.neg()?, name)?];
    for (account, amount) in sums {
        lines.push(side(account, amount, name)?);
    }
    entry::create_posted(tx, vals! { "date" => date, "ref" => name }, lines)?;
    Ok(())
}
