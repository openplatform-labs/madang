//! What is written down of a document: the fields that two companies have agreed on, always in the same order. `API.md`
//! says what each of them means. Another order or another field is another format, see `FORMAT`.

use super::Kind;
use crate::order::{ACCEPTED, APPROVER, CHANNEL, MEMBER, SUM};
use crate::{channel, key, mark, member};
use app_account::{entry, tax, term};
use app_base::{company, partner, pricelist, product, unit};
use app_sale::{line, order};
use app_stock::{moves, transfer};
use mbase::crypto::{sha256, to_hex};
use mbase::{Json, Res};
use mkernel::*;

/// Whether a print was made for the same thing is all that it is asked, so half of it will do.
const PRINT_LETTERS: usize = 32;
pub(super) const STATE: &str = "state";
/// The states in which a document counts.
pub(super) const CONFIRMED: &str = "confirmed";
pub(super) const POSTED: &str = "posted";
/// It isn't there any more.
pub(super) const GONE: &str = "gone";

/// How to tell which record a field leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Telling {
    /// By its mark, and with the name that it has now. Gives a mark to what has none.
    Whole,
    /// By its number, which nobody outside ever sees. Nothing is written and no name is read.
    Brief,
}

type Parts = Vec<(&'static str, Json)>;

/// What the evidence keeps.
pub(super) fn document(tx: &mut Tx, kind: Kind, id: i64) -> Res<Json> {
    tell(tx, Telling::Whole, kind, id)
}

/// Changes whenever `document` would, but for the names.
pub(super) fn print(tx: &mut Tx, kind: Kind, id: i64) -> Res<String> {
    let text = tell(tx, Telling::Brief, kind, id)?.to_string();
    let mut print = to_hex(&sha256(text.as_bytes()));
    print.truncate(PRINT_LETTERS);
    Ok(print)
}

/// What `print` of an order reads.
pub(super) const OF_ORDER: &[&str] = &[
    "state",
    "name",
    "confirmed_on",
    "commercial_id",
    "delivery_partner_id",
    "customer_ref",
    "currency_id",
    "term_id",
    "pricelist_id",
    "channel_id",
    "note",
    "untaxed",
    "tax",
    "total",
    "line_ids.sequence",
    "line_ids.kind",
    "line_ids.product_id",
    "line_ids.option_ids",
    "line_ids.name",
    "line_ids.quantity",
    "line_ids.unit_id",
    "line_ids.unit_price",
    "line_ids.discount",
    "line_ids.tax_ids",
    "line_ids.untaxed",
];

/// And of an invoice.
pub(super) const OF_INVOICE: &[&str] = &[
    "state",
    "kind",
    "name",
    "date",
    "invoice_date",
    "due",
    "commercial_id",
    "ref",
    "currency_id",
    "term_id",
    "untaxed",
    "tax",
    "total",
    "item_ids.sequence",
    "item_ids.kind",
    "item_ids.product_id",
    "item_ids.name",
    "item_ids.quantity",
    "item_ids.unit_id",
    "item_ids.unit_price",
    "item_ids.discount",
    "item_ids.tax_ids",
    "item_ids.untaxed",
];

fn tell(tx: &mut Tx, how: Telling, kind: Kind, id: i64) -> Res<Json> {
    let model = kind.model();
    let state = tx.text(model, id, STATE)?;
    let counts = match kind {
        Kind::Quote | Kind::Delivery | Kind::Key => true,
        Kind::Order => state == CONFIRMED,
        Kind::Invoice => state == POSTED,
    };
    let mut all: Parts = Vec::new();
    if kind != Kind::Key {
        all.push(("number", words(&tx.text(model, id, "name")?)));
    }
    // A quotation is agreed to as it is, whatever becomes of it.
    if kind != Kind::Quote {
        all.push((STATE, words(&state)));
    }
    if counts {
        all.extend(match kind {
            Kind::Quote | Kind::Order => of_order(tx, how, kind, id)?,
            Kind::Delivery => of_delivery(tx, how, id)?,
            Kind::Invoice => of_invoice(tx, how, id)?,
            Kind::Key => of_key(tx, how, id)?,
        });
    }
    Ok(Json::obj(all))
}

/// Of a document that isn't there any more.
pub(super) fn gone(number: &str) -> Json {
    Json::obj(vec![("number", words(number)), (STATE, words(GONE))])
}

fn of_order(tx: &mut Tx, how: Telling, kind: Kind, id: i64) -> Res<Parts> {
    let model = order::MODEL;
    let mut all = match kind {
        Kind::Quote => vec![
            ("accepted_by", accepted_by(tx, how, id)?),
            ("accepted", moment(tx, model, id, ACCEPTED)?),
            ("seen_total", amount(tx, model, id, SUM)?),
        ],
        _ => vec![("confirmed", day(tx, model, id, "confirmed_on")?)],
    };
    all.extend(vec![
        ("customer", link(tx, how, model, id, "commercial_id")?),
        (
            "deliver_to",
            link(tx, how, model, id, "delivery_partner_id")?,
        ),
        ("reference", words(&tx.text(model, id, "customer_ref")?)),
        ("channel", link(tx, how, model, id, CHANNEL)?),
        ("price_list", link(tx, how, model, id, "pricelist_id")?),
        ("terms", link(tx, how, model, id, "term_id")?),
        ("currency", link(tx, how, model, id, "currency_id")?),
        ("note", words(&tx.text(model, id, "note")?)),
    ]);
    let mut lines = Vec::new();
    for id in in_order(tx, model, id, "line_ids", line::MODEL)? {
        let model = line::MODEL;
        let mut one = vec![
            ("kind", words(&tx.text(model, id, "kind")?)),
            ("product", link(tx, how, model, id, "product_id")?),
            (
                "options",
                links(tx, how, model, id, "option_ids", product::OPTION)?,
            ),
            ("text", words(&tx.text(model, id, "name")?)),
        ];
        one.extend(figures(tx, how, model, id)?);
        lines.push(Json::obj(one));
    }
    all.push(("lines", Json::Arr(lines)));
    all.extend(sums(tx, model, id)?);
    Ok(all)
}

fn of_invoice(tx: &mut Tx, how: Telling, id: i64) -> Res<Parts> {
    let model = entry::MODEL;
    let mut all = vec![
        ("kind", words(&tx.text(model, id, "kind")?)),
        ("date", day(tx, model, id, "date")?),
        ("invoice_date", day(tx, model, id, "invoice_date")?),
        ("due", day(tx, model, id, "due")?),
        ("customer", link(tx, how, model, id, "commercial_id")?),
        ("reference", words(&tx.text(model, id, "ref")?)),
        ("terms", link(tx, how, model, id, "term_id")?),
        ("currency", link(tx, how, model, id, "currency_id")?),
    ];
    let mut lines = Vec::new();
    for id in in_order(tx, model, id, "item_ids", entry::LINE)? {
        let model = entry::LINE;
        let mut one = vec![
            ("kind", words(&tx.text(model, id, "kind")?)),
            ("product", link(tx, how, model, id, "product_id")?),
            ("text", words(&tx.text(model, id, "name")?)),
        ];
        one.extend(figures(tx, how, model, id)?);
        lines.push(Json::obj(one));
    }
    all.push(("lines", Json::Arr(lines)));
    all.extend(sums(tx, model, id)?);
    Ok(all)
}

/// A line of an order and one of an invoice call these the same.
fn figures(tx: &mut Tx, how: Telling, model: &str, id: i64) -> Res<Parts> {
    Ok(vec![
        ("quantity", amount(tx, model, id, "quantity")?),
        ("unit", link(tx, how, model, id, "unit_id")?),
        ("price", amount(tx, model, id, "unit_price")?),
        ("discount", amount(tx, model, id, "discount")?),
        ("taxes", links(tx, how, model, id, "tax_ids", tax::MODEL)?),
        ("untaxed", amount(tx, model, id, "untaxed")?),
    ])
}

fn sums(tx: &mut Tx, model: &str, id: i64) -> Res<Parts> {
    Ok(vec![
        ("untaxed", amount(tx, model, id, "untaxed")?),
        ("tax", amount(tx, model, id, "tax")?),
        ("total", amount(tx, model, id, "total")?),
    ])
}

fn of_delivery(tx: &mut Tx, how: Telling, id: i64) -> Res<Parts> {
    let model = transfer::MODEL;
    let mut lines = Vec::new();
    for id in in_order(tx, model, id, "move_ids", moves::MODEL)? {
        let model = moves::MODEL;
        // What was planned with the others and didn't go.
        if tx.text(model, id, STATE)? != "done" {
            continue;
        }
        lines.push(Json::obj(vec![
            ("product", link(tx, how, model, id, "product_id")?),
            ("quantity", amount(tx, model, id, "done")?),
            ("unit", link(tx, how, model, id, "product_unit_id")?),
        ]));
    }
    Ok(vec![
        ("order", words(&tx.text(model, id, "sale_id.name")?)),
        ("date", day(tx, model, id, "done_date")?),
        ("deliver_to", link(tx, how, model, id, "partner_id")?),
        ("lines", Json::Arr(lines)),
    ])
}

fn of_key(tx: &mut Tx, how: Telling, id: i64) -> Res<Parts> {
    let model = key::MODEL;
    Ok(vec![
        ("owner", words(&tx.text(model, id, "owner")?)),
        ("member", link(tx, how, model, id, "member_id")?),
        ("algorithm", words(&tx.text(model, id, "algorithm")?)),
        ("public", words(&tx.text(model, id, "public")?)),
        ("credential", words(&tx.text(model, id, "credential")?)),
        ("place", words(&tx.text(model, id, "place")?)),
    ])
}

/// The lines as they stand on the document.
fn in_order(tx: &mut Tx, model: &str, id: i64, name: &str, line: &str) -> Res<Vec<i64>> {
    let mut lines = Vec::new();
    for id in tx.links(model, id, name)? {
        lines.push((tx.int(line, id, "sequence")?, id));
    }
    lines.sort_unstable();
    Ok(lines.into_iter().map(|(_, id)| id).collect())
}

fn words(text: &str) -> Json {
    Json::from(text)
}

/// As text, so that no program reads it as a number that is almost the same.
fn amount(tx: &mut Tx, model: &str, id: i64, name: &str) -> Res<Json> {
    Ok(words(&tx.dec(model, id, name)?.to_string()))
}

fn day(tx: &mut Tx, model: &str, id: i64, name: &str) -> Res<Json> {
    let date = tx.date(model, id, name)?;
    Ok(date.map_or(Json::Null, |date| words(&date.to_string())))
}

fn moment(tx: &mut Tx, model: &str, id: i64, name: &str) -> Res<Json> {
    match tx.datetime(model, id, name)? {
        Some(at) => Ok(words(&super::utc(at)?)),
        None => Ok(Json::Null),
    }
}

/// Whoever has asked for an order may not be the one who had to say yes to it.
fn accepted_by(tx: &mut Tx, how: Telling, order: i64) -> Res<Json> {
    let who = match tx.link(order::MODEL, order, APPROVER)? {
        Some(_) => APPROVER,
        None => MEMBER,
    };
    link(tx, how, order::MODEL, order, who)
}

fn link(tx: &mut Tx, how: Telling, model: &str, id: i64, name: &str) -> Res<Json> {
    let Some(to) = tx.link(model, id, name)? else {
        return Ok(Json::Null);
    };
    let target = match name {
        MEMBER | APPROVER => member::MODEL,
        CHANNEL => channel::MODEL,
        "commercial_id" | "delivery_partner_id" | "partner_id" => partner::MODEL,
        "pricelist_id" => pricelist::MODEL,
        "term_id" => term::MODEL,
        "currency_id" => app_base::currency::MODEL,
        "product_id" => product::MODEL,
        _ => unit::MODEL,
    };
    one(tx, how, target, to)
}

fn links(tx: &mut Tx, how: Telling, model: &str, id: i64, name: &str, to: &str) -> Res<Json> {
    let mut ids = tx.links(model, id, name)?;
    ids.sort_unstable();
    let mut all = Vec::new();
    for id in ids {
        all.push(one(tx, how, to, id)?);
    }
    Ok(Json::Arr(all))
}

fn one(tx: &mut Tx, how: Telling, model: &str, id: i64) -> Res<Json> {
    if how == Telling::Brief {
        return Ok(Json::from(id));
    }
    let mut all = vec![("mark", words(&mark::of(tx, model, id)?))];
    match model {
        partner::MODEL => all.extend(of_partner(tx, id)?),
        // What we call our customers and our prices is nobody else's business, and nobody's name is written down.
        member::MODEL | channel::MODEL | pricelist::MODEL => {}
        product::MODEL => all.push(("name", words(&tx.text(model, id, "full_name")?))),
        _ => all.push(("name", words(&tx.label(model, id)?))),
    }
    Ok(Json::obj(all))
}

/// Of a person only the mark: who has to be forgotten some day must not be in what can't be changed.
fn of_partner(tx: &mut Tx, id: i64) -> Res<Parts> {
    let model = partner::MODEL;
    let kind = tx.text(model, id, "type")?;
    if kind == "person" || kind == "contact" {
        return Ok(Vec::new());
    }
    let mut all = vec![("name", words(&tx.text(model, id, "name")?))];
    if kind == "company" {
        let number = tx.text(model, id, "business_number")?;
        all.push(("business_number", words(&number)));
    }
    all.push(("address", words(&tx.text(model, id, "address")?)));
    Ok(all)
}

/// Who sells, or who buys.
pub(super) fn party(tx: &mut Tx, model: &str, id: i64) -> Res<Json> {
    if model == company::MODEL {
        let own = tx.link(model, id, "partner_id")?;
        return own.map_or(Ok(Json::Null), |own| {
            one(tx, Telling::Whole, partner::MODEL, own)
        });
    }
    one(tx, Telling::Whole, model, id)
}

/// Without the names, which may become others while the document stays what it is.
pub(super) fn bare(json: &Json) -> Json {
    match json {
        Json::Obj(all) => match json.get("mark") {
            Some(mark) => mark.clone(),
            None => {
                let bared = all.iter().map(|(name, it)| (name.clone(), bare(it)));
                Json::Obj(bared.collect())
            }
        },
        Json::Arr(all) => Json::Arr(all.iter().map(bare).collect()),
        other => other.clone(),
    }
}
