//! What was agreed on, kept as the very bytes that it was then, with their hash. Each evidence has the hash of the one
//! before it, so none can be changed or taken out without all after it. Whoever can rewrite everything here can make the
//! hashes again as well: that only those can find who keep them elsewhere, which are the program of `service` and every
//! customer with a file of `file`. `docs/COMMERCE.md` section 7 says why it is made like this.

pub mod check;
mod content;
pub mod file;
mod rules;
mod screens;
pub(crate) mod service;
pub mod sign;
mod trouble;
pub mod watch;

pub(crate) use screens::screens;
pub use trouble::MODEL as TROUBLE;

use crate::key;
use app_account::entry;
use app_base::{company, partner};
use app_sale::order;
use app_stock::transfer;
use mbase::crypto::{random_bytes, sha256, to_hex};
use mbase::{DateTime, Error, Json, Res, Zone};
use mkernel::*;

pub const MODEL: &str = "commerce.evidence";
/// The last one of each company.
const HEAD: &str = "commerce.head";
/// What the bytes begin with. Old evidence is never made again, so it stays readable whatever comes after this.
pub const FORMAT: &str = "madang-evidence/1";
/// Without them, whoever has only the hash could try which price and quantity fit.
const RANDOM_BYTES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// What the customer has said yes to, whatever becomes of it.
    Quote,
    Order,
    /// That the customer has got the goods.
    Delivery,
    Invoice,
    /// A key that somebody signs with.
    Key,
}

const KINDS: [(Kind, &str, &str); 5] = [
    (Kind::Quote, "quote", "고객이 수락한 것"),
    (Kind::Order, "order", "확정한 주문"),
    (Kind::Delivery, "delivery", "납품 확인"),
    (Kind::Invoice, "invoice", "청구서"),
    (Kind::Key, "key", "서명 열쇠"),
];

impl Kind {
    pub fn code(self) -> &'static str {
        KINDS
            .iter()
            .find(|(kind, _, _)| *kind == self)
            .map_or("", |(_, code, _)| *code)
    }

    pub fn label(self) -> &'static str {
        KINDS
            .iter()
            .find(|(kind, _, _)| *kind == self)
            .map_or("", |(_, _, label)| *label)
    }

    pub fn of(code: &str) -> Res<Kind> {
        KINDS
            .iter()
            .find(|(_, known, _)| *known == code)
            .map(|(kind, _, _)| *kind)
            .ok_or_else(|| Error::Bug(format!("no evidence is called {code}")))
    }

    pub(crate) fn model(self) -> &'static str {
        match self {
            Kind::Quote | Kind::Order => order::MODEL,
            Kind::Delivery => transfer::MODEL,
            Kind::Invoice => entry::MODEL,
            Kind::Key => key::MODEL,
        }
    }

    /// The field of the evidence that leads to the document.
    fn link(self) -> &'static str {
        match self {
            Kind::Quote | Kind::Order => "order_id",
            Kind::Delivery => "transfer_id",
            Kind::Invoice => "entry_id",
            Kind::Key => "key_id",
        }
    }

    /// Whether the customer says yes to it.
    pub(crate) fn is_for_customer(self) -> bool {
        matches!(self, Kind::Quote | Kind::Order | Kind::Delivery)
    }
}

/// What can't be changed once the transaction has ended.
const FIXED: [&str; 8] = [
    "company_id",
    "no",
    "kind",
    "res_id",
    "edition",
    "text",
    "hash",
    "made",
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let kinds: Vec<(&str, &str)> = KINDS
        .iter()
        .map(|(_, code, label)| (*code, *label))
        .collect();
    b.model(MODEL, "거래 증거")
        .field(
            "company_id",
            many2one("회사", company::MODEL)
                .required()
                .on_delete_restrict(),
        )
        .field("no", integer("번호").required())
        .field("kind", choice("종류", &kinds).required())
        .field("number", text("문서"))
        .field("customer_id", many2one("고객사", partner::MODEL))
        .field("edition", integer("판").required())
        .field("reason", text("까닭"))
        .field("made", datetime("만든 때").required())
        // The bytes themselves, and nothing else is ever hashed.
        .field("text", multiline("내용").required())
        .field("hash", text("해시(SHA-256)").required().indexed())
        .field("res_id", integer("문서의 번호").required().indexed())
        .field("order_id", many2one("주문", order::MODEL))
        // Of an invoice for more than one.
        .field("more_order_ids", many2many("다른 주문", order::MODEL))
        .field("transfer_id", many2one("출고", transfer::MODEL))
        .field("entry_id", many2one("청구서", entry::MODEL))
        .field("key_id", many2one("열쇠", key::MODEL))
        .field("is_latest", boolean("지금의 판").default(true))
        // The customer had said yes to an edition before this one.
        .field("is_again", boolean("다시 확인받을 것"))
        .title("number")
        .order("no desc, id desc")
        .unique(&["company_id", "no"], "이미 있는 증거의 번호입니다.")
        .on_change(&FIXED, keep)
        .on_delete(keep)
        .private_names()
        .done()?;
    // No rule opens it to anybody.
    b.model(HEAD, "마지막 증거")
        .field("company_id", many2one("회사", company::MODEL).required())
        .field("last_id", many2one("증거", MODEL))
        // Once more, for the case that somebody takes it away.
        .field("last_no", integer("번호"))
        .field("last_hash", text("해시"))
        .unique(&["company_id"], "회사마다 하나입니다.")
        .done()?;
    sign::register(b)?;
    watch::register(b)?;
    trouble::register(b)?;
    rules::register(b)?;
    b.serve(Service::new(
        service::NAME,
        "증거의 해시를 따로 적고 서명하기",
        service::answer,
    ));
    Ok(())
}

fn keep(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !tx.is_new(MODEL, *id)? {
            return Err(crate::refuse("거래 증거는 바꾸거나 지울 수 없습니다."));
        }
    }
    Ok(())
}

/// Changes with everything that somebody would say yes to.
pub(crate) fn print_of_quote(tx: &mut Tx, order: i64) -> Res<String> {
    content::print(tx, Kind::Quote, order)
}

pub(super) fn utc(at: DateTime) -> Res<String> {
    Ok(format!("{}Z", at.iso_in(Zone::from_minutes(0)?)))
}

/// A hash as it is told, of the text that is kept.
pub(crate) fn hash(text: &str) -> String {
    to_hex(&sha256(text.as_bytes()))
}

/// The last edition of a document.
pub(crate) fn latest(tx: &mut Tx, kind: Kind, id: i64) -> Res<Option<i64>> {
    let own = field("res_id")
        .eq(id)
        .and(field("kind").eq(kind.code()))
        .and(field("is_latest").eq(true));
    tx.find(MODEL, own)
}

/// Where the chain of a company ends.
#[derive(Debug, Clone, Default)]
pub(crate) struct Last {
    /// Nothing if somebody has taken it away.
    pub id: Option<i64>,
    pub no: i64,
    pub hash: Option<String>,
}

pub(crate) fn last_of(tx: &mut Tx, company: i64) -> Res<Last> {
    match tx.find(HEAD, field("company_id").eq(company))? {
        Some(head) => {
            let id = tx.link(HEAD, head, "last_id")?;
            Ok(Last {
                id: id.filter(|id| tx.exists(MODEL, *id).unwrap_or_default()),
                no: tx.int(HEAD, head, "last_no")?,
                hash: Some(tx.text(HEAD, head, "last_hash")?),
            })
        }
        None => Ok(Last::default()),
    }
}

/// The last evidence of everything that belongs to this order.
pub(crate) fn last_of_deal(tx: &mut Tx, order: i64) -> Res<Option<i64>> {
    let own = field("order_id")
        .eq(order)
        .or(field("more_order_ids").eq(order));
    tx.find(MODEL, own)
}

/// What an evidence is about.
struct About {
    kind: Kind,
    id: i64,
    company: i64,
    customer: Option<i64>,
    orders: Vec<i64>,
}

fn about(tx: &mut Tx, kind: Kind, id: i64) -> Res<About> {
    let model = kind.model();
    let (customer, orders) = match kind {
        Kind::Quote | Kind::Order => (tx.link(model, id, "commercial_id")?, vec![id]),
        Kind::Delivery => {
            let orders: Vec<i64> = tx.link(model, id, "sale_id")?.into_iter().collect();
            (tx.link(model, id, "sale_id.commercial_id")?, orders)
        }
        Kind::Invoice => {
            let mut orders = tx.links(model, id, "sale_order_ids")?;
            orders.sort_unstable();
            (tx.link(model, id, "commercial_id")?, orders)
        }
        Kind::Key => (tx.link(model, id, "member_id.customer_id")?, Vec::new()),
    };
    let company = tx.link(model, id, "company_id")?;
    Ok(About {
        kind,
        id,
        company: company.ok_or_else(|| Error::Bug(format!("{model} without a company")))?,
        customer,
        orders,
    })
}

/// Writes down what a document says now, unless that is what its last evidence says. `reason` is for what the contents
/// don't show by themselves. Nothing happens in a company that keeps no evidence.
pub(crate) fn note(tx: &mut Tx, kind: Kind, id: i64, reason: &str) -> Res<Option<i64>> {
    let about = about(tx, kind, id)?;
    if !watch::is_on(tx, about.company)? {
        return Ok(None);
    }
    let document = content::document(tx, kind, id)?;
    write_down(tx, &about, &document, reason)
}

/// The document goes, and that is written down as well.
pub(crate) fn note_gone(tx: &mut Tx, kind: Kind, id: i64) -> Res<()> {
    if let Some(former) = latest(tx, kind, id)? {
        let about = about(tx, kind, id)?;
        let number = tx.text(MODEL, former, "number")?;
        write_down(tx, &about, &content::gone(&number), "")?;
    }
    Ok(())
}

/// As one write: what waits for its turn writes evidence as well, and has to find this one complete.
fn write_down(tx: &mut Tx, about: &About, document: &Json, reason: &str) -> Res<Option<i64>> {
    tx.together(|tx| write_next(tx, about, document, reason))
}

fn write_next(tx: &mut Tx, about: &About, document: &Json, reason: &str) -> Res<Option<i64>> {
    let former = latest(tx, about.kind, about.id)?;
    let last = last_of(tx, about.company)?;
    // Nobody has seen yet what this transaction has written, so a second thought of it takes the place of the first.
    if let Some(own) = former
        && Some(own) == last.id
        && tx.is_new(MODEL, own)?
    {
        rewrite(tx, own, document)?;
        return Ok(Some(own));
    }
    let before = match former {
        Some(former) => Some(said(tx, former)?),
        None => None,
    };
    if before
        .as_ref()
        .is_some_and(|it| content::bare(it) == content::bare(document))
    {
        return Ok(former);
    }
    let reason = match &before {
        Some(before) if reason.is_empty() => rules::difference(before, document),
        _ => reason.to_string(),
    };
    let edition = match former {
        Some(former) => tx.int(MODEL, former, "edition")?,
        None => 0,
    };
    let mut deal = Vec::new();
    for order in &about.orders {
        if let Some(one) = last_of_deal(tx, *order)?
            && !deal.contains(&one)
        {
            deal.push(one);
        }
    }
    let head = Head {
        no: last.no.checked_add(1).ok_or(Error::Overflow)?,
        edition: edition.checked_add(1).ok_or(Error::Overflow)?,
        former: hash_of(tx, former)?,
        previous: last.hash.as_deref().map_or(Json::Null, words),
        deal: {
            let mut hashes = Vec::new();
            for one in deal {
                hashes.push(words(&tx.text(MODEL, one, "hash")?));
            }
            Json::Arr(hashes)
        },
        seller: content::party(tx, company::MODEL, about.company)?,
        buyer: match about.customer {
            Some(customer) => content::party(tx, partner::MODEL, customer)?,
            None => Json::Null,
        },
    };
    let made = tx.now();
    let text = head.text(about.kind, &utc(made)?, &reason, document)?;
    let hash = hash(&text);
    let is_again = match former {
        Some(former) => tx.flag(MODEL, former, "is_again")? || sign::is_agreed(tx, former)?,
        None => false,
    };
    if let Some(former) = former {
        tx.set(MODEL, former, "is_latest", false)?;
    }
    let number = document.get("number").and_then(Json::as_str);
    let mut orders = about.orders.iter().copied();
    let mut vals = vals! {
        "company_id" => about.company,
        "no" => head.no,
        "kind" => about.kind.code(),
        "number" => number.unwrap_or(about.kind.label()),
        "customer_id" => about.customer,
        "edition" => head.edition,
        "reason" => reason,
        "made" => made,
        "hash" => &hash,
        "text" => text,
        "res_id" => about.id,
        "is_again" => is_again,
        "order_id" => orders.next(),
        "more_order_ids" => orders.collect::<Vec<i64>>(),
    };
    if document.get(content::STATE).and_then(Json::as_str) != Some(content::GONE) {
        vals.put(about.kind.link(), about.id);
    } else if about.kind.link() == "order_id" {
        vals.put("order_id", Value::Null);
    }
    let made = tx.create(MODEL, vals)?;
    let end = vals! { "last_id" => made, "last_no" => head.no, "last_hash" => hash };
    match tx.find(HEAD, field("company_id").eq(about.company))? {
        Some(own) => tx.write(HEAD, &[own], end)?,
        None => {
            tx.create(HEAD, end.set("company_id", about.company))?;
        }
    }
    Ok(Some(made))
}

fn hash_of(tx: &mut Tx, evidence: Option<i64>) -> Res<Json> {
    match evidence {
        Some(id) => Ok(words(&tx.text(MODEL, id, "hash")?)),
        None => Ok(Json::Null),
    }
}

fn words(text: &str) -> Json {
    Json::from(text)
}

/// What stands before the document.
struct Head {
    no: i64,
    edition: i64,
    /// The hashes of the last edition of the same document, of the last evidence of the company, and of the last ones of
    /// the same deal.
    former: Json,
    previous: Json,
    deal: Json,
    seller: Json,
    buyer: Json,
}

impl Head {
    fn text(&self, kind: Kind, made: &str, reason: &str, document: &Json) -> Res<String> {
        let all = vec![
            ("format", words(FORMAT)),
            ("kind", words(kind.code())),
            ("no", Json::from(self.no)),
            ("edition", Json::from(self.edition)),
            ("previous", self.previous.clone()),
            ("former", self.former.clone()),
            ("deal", self.deal.clone()),
            ("random", words(&to_hex(&random_bytes(RANDOM_BYTES)?))),
            ("made", words(made)),
            ("reason", words(reason)),
            ("seller", self.seller.clone()),
            ("buyer", self.buyer.clone()),
            ("document", document.clone()),
        ];
        Ok(Json::obj(all).to_string())
    }
}

/// Another document in an evidence of this transaction. All that stands before it stays, but for the reason.
fn rewrite(tx: &mut Tx, id: i64, document: &Json) -> Res<()> {
    let mut told = read(tx, id)?;
    let was = told.get("document").cloned().unwrap_or(Json::Null);
    if content::bare(&was) == content::bare(document) {
        return Ok(());
    }
    let former = told.get("former").and_then(Json::as_str);
    let former = match former {
        Some(hash) => tx.find(MODEL, field("hash").eq(hash))?,
        None => None,
    };
    let reason = match former {
        Some(former) => Some(rules::difference(&said(tx, former)?, document)),
        None => None,
    };
    if let Json::Obj(all) = &mut told {
        for (name, value) in all {
            match (name.as_str(), &reason) {
                ("document", _) => *value = document.clone(),
                ("reason", Some(reason)) => *value = words(reason),
                _ => {}
            }
        }
    }
    let text = told.to_string();
    let hash = hash(&text);
    let mut vals = vals! { "hash" => &hash, "text" => text };
    if let Some(reason) = reason {
        vals.put("reason", reason);
    }
    tx.write(MODEL, &[id], vals)?;
    // It is the last one, or it would not be written again.
    for head in tx.search(HEAD, field("last_id").eq(id))? {
        tx.set(HEAD, head, "last_hash", &hash)?;
    }
    Ok(())
}

pub(crate) fn read(tx: &mut Tx, id: i64) -> Res<Json> {
    Json::parse(&tx.text(MODEL, id, "text")?)
}

/// The document of an evidence.
fn said(tx: &mut Tx, id: i64) -> Res<Json> {
    let told = read(tx, id)?;
    Ok(told.get("document").cloned().unwrap_or(Json::Null))
}

/// Our person hears of a new key, since with it somebody signs for the customer.
pub(crate) fn tell_key(tx: &mut Tx, company: i64, key: i64) -> Res<()> {
    trouble::tell(
        tx,
        company,
        key::MODEL,
        key,
        "고객이 등록한 서명 열쇠를 그 사람에게 확인하기",
    )
}

pub(crate) fn kind_of(tx: &mut Tx, id: i64) -> Res<Kind> {
    Kind::of(&tx.text(MODEL, id, "kind")?)
}
