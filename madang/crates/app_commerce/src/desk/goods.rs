//! What there is to buy, and what it costs this customer.

use super::{MOST, amount, bad, denied, maybe, missing, own, page, rows, words};
use crate::member::Me;
use crate::{channel, mark};
use app_base::pricelist::{self, Want};
use app_base::product;
use app_stock::levels;
use mbase::{Dec, Json, Res};
use mkernel::*;

/// How long what they look for may be.
const LONGEST: usize = 200;

pub(super) fn visible(tx: &mut Tx, me: &Me) -> Res<Domain> {
    tx.sudo(|tx| channel::visible(tx, me.channel, me.company, me.customer))
}

pub(super) fn products(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    let mut wanted = visible(tx, me)?;
    if let Some(text) = maybe(body, "text")?
        && !text.trim().is_empty()
    {
        let text = text.trim();
        if text.chars().count() > LONGEST {
            return Err(bad("text"));
        }
        wanted = wanted.and(
            field("full_name")
                .contains(text)
                .or(field("code").contains(text)),
        );
    }
    let (ids, has_more) = page(tx, product::MODEL, wanted, "full_name, id", body)?;
    let marks = mark::of_all(tx, product::MODEL, &ids)?;
    tx.sudo(|tx| {
        let mut found = Vec::new();
        for id in ids {
            found.push(Json::obj(vec![
                ("mark", words(marks.get(&id).map_or("", |it| it.as_str()))),
                ("name", words(&tx.text(product::MODEL, id, "full_name")?)),
                ("code", words(&tx.text(product::MODEL, id, "code")?)),
                (
                    "unit",
                    words(&tx.link_label(product::MODEL, id, "unit_id")?),
                ),
                (
                    "text",
                    words(&tx.text(product::MODEL, id, "template_id.sale_text")?),
                ),
            ]));
        }
        Ok(rows(found, has_more))
    })
}

/// `"lines": [{"mark", "quantity"}]`, each as a product that they may see. One product twice would get another price than
/// both together.
pub(super) fn wanted(tx: &mut Tx, me: &Me, body: &Json) -> Res<Vec<(i64, Dec)>> {
    let lines = body.arr("lines").map_err(|_| bad("lines"))?;
    if lines.is_empty() || lines.len() > MOST {
        return Err(bad("lines"));
    }
    let visible = visible(tx, me)?;
    let mut found: Vec<(i64, Dec)> = Vec::new();
    for line in lines {
        let quantity = line.dec("quantity").map_err(|_| bad("quantity"))?;
        if quantity <= Dec::ZERO {
            return Err(bad("quantity"));
        }
        let mark = line.str("mark").map_err(|_| bad("mark"))?;
        let id = own(tx, product::MODEL, &visible, mark)?;
        if found.iter().any(|(known, _)| *known == id) {
            return Err(bad("lines"));
        }
        found.push((id, quantity));
    }
    Ok(found)
}

/// The price of one unit of each at this quantity, and a word about the stock. Without a price somebody of us has to say
/// one.
pub(super) fn prices(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    if !me.sees_prices {
        return Err(denied());
    }
    let wants = wanted(tx, me, body)?;
    let ids: Vec<i64> = wants.iter().map(|(id, _)| *id).collect();
    let marks = mark::of_all(tx, product::MODEL, &ids)?;
    tx.sudo(|tx| {
        let list = channel::prices(tx, me.channel, me.partner)?;
        let currency = pricelist::currency_of(tx, list)?;
        let currency = tx.label("res.currency", currency)?;
        let tells_stock = tx.flag(channel::MODEL, me.channel, "tells_stock")?;
        let place = channel::warehouse(tx, me.channel, me.company)?;
        let stock = levels::of_all(tx, &ids, Some(place))?;
        let today = tx.today();
        let mut found = Vec::new();
        for (id, quantity) in wants {
            let want = Want {
                product: id,
                quantity,
                unit: tx
                    .link(product::MODEL, id, "unit_id")?
                    .ok_or_else(missing)?,
                date: today,
                options: Vec::new(),
            };
            let price = pricelist::price(tx, list, &want)?.price;
            let price = if price > Dec::ZERO {
                amount(price)
            } else {
                Json::Null
            };
            let mut row = vec![
                ("mark", words(marks.get(&id).map_or("", |it| it.as_str()))),
                ("price", price),
            ];
            if tells_stock {
                let own = stock.get(&id).copied().unwrap_or_default();
                let is_kept = tx.flag(product::MODEL, id, "is_stocked")?;
                row.push(("stock", words(stock_word(is_kept, &own, quantity))));
            }
            found.push(Json::obj(row));
        }
        Ok(Json::obj(vec![
            ("currency", words(&currency)),
            ("rows", Json::Arr(found)),
        ]))
    })
}

/// No number: a competitor could count our stock with it.
fn stock_word(is_kept: bool, own: &levels::Levels, quantity: Dec) -> &'static str {
    if is_kept && own.free >= quantity {
        "있음"
    } else if is_kept && own.coming > Dec::ZERO {
        "들어올 예정"
    } else {
        "문의"
    }
}
