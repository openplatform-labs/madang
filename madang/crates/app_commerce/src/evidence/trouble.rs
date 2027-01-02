//! What doesn't fit. It stops nobody from working: somebody has to look at it, and when it fits again it closes itself.

use super::{MODEL as EVIDENCE, watch};
use app_account::entry;
use app_base::company;
use app_crm::{MANAGER, OWN};
use app_sale::order;
use app_stock::transfer;
use mbase::Res;
use mkernel::*;

pub const MODEL: &str = "commerce.trouble";
const OPEN: &str = "open";
const KNOWN: &str = "known";
const OVER: &str = "over";
/// How many of one check are written down one by one. Whoever has changed more has changed everything.
const MOST: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum What {
    /// A number of the chain isn't there.
    Gap,
    /// The bytes don't have their hash, or don't say what stands beside them.
    Text,
    /// It names another evidence before it than there is.
    Chain,
    /// The document says something else than its last evidence.
    Document,
    /// A document that counts has no evidence.
    Missing,
    /// The program that keeps the hashes has another one.
    Kept,
    /// A signature of a customer doesn't fit their key.
    Signature,
}

const WHATS: [(What, &str, &str); 7] = [
    (What::Gap, "gap", "증거가 빠짐"),
    (What::Text, "text", "증거가 고쳐짐"),
    (What::Chain, "chain", "증거의 줄이 끊김"),
    (What::Document, "document", "문서가 증거와 다름"),
    (What::Missing, "missing", "증거가 없는 문서"),
    (What::Kept, "kept", "따로 둔 해시와 다름"),
    (What::Signature, "signature", "고객의 서명이 맞지 않음"),
];

fn code(what: What) -> &'static str {
    WHATS
        .iter()
        .find(|(known, _, _)| *known == what)
        .map_or("", |(_, code, _)| *code)
}

/// One thing that doesn't fit.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    pub what: What,
    /// Tells it from the others of its kind, and stays the same as long as it isn't put right.
    pub about: String,
    pub detail: String,
    pub evidence: Option<i64>,
    /// The document, as the field here that leads to it.
    pub document: Option<(&'static str, i64)>,
}

pub(super) fn register(b: &mut Builder) -> Res<()> {
    let whats: Vec<(&str, &str)> = WHATS
        .iter()
        .map(|(_, code, label)| (*code, *label))
        .collect();
    let states = [(OPEN, "살펴볼 것"), (KNOWN, "살펴봄"), (OVER, "다시 맞음")];
    b.model(MODEL, "증거와 다른 것")
        .field("company_id", many2one("회사", company::MODEL).required())
        .field("what", choice("무엇이", &whats).required())
        .field("about", text("어느 것").required().indexed())
        .field("detail", text("내용"))
        .field("evidence_id", many2one("증거", EVIDENCE))
        .field("order_id", many2one("주문", order::MODEL).indexed())
        .field("entry_id", many2one("청구서", entry::MODEL).indexed())
        .field("transfer_id", many2one("출고", transfer::MODEL))
        .field(
            "state",
            choice("상태", &states)
                .required()
                .default(OPEN)
                .indexed()
                .tracked(),
        )
        .field("found", datetime("찾은 때").required())
        .field("ended", datetime("다시 맞은 때"))
        .field("note", multiline("살펴본 내용").tracked())
        .title("about")
        .order("id desc")
        .logged()
        .action(
            Action::new("know", "살펴봤음", know)
                .groups(&[MANAGER])
                .visible_when(field("state").eq(OPEN))
                .ask(
                    "까닭을 찾았습니까? 문서와 증거는 그대로 두고, 이 줄만 '살펴봄'으로 바꿉니다.",
                ),
        )
        .permit(MANAGER, "r", Domain::All)
        .permit(
            OWN,
            "r",
            field("order_id")
                .allows(Access::Read)
                .or(field("entry_id").allows(Access::Read)),
        )
        .restrict("r", in_my_companies())
        .done()?;
    b.extend(order::MODEL)
        .field("trouble_ids", one2many("증거와 다른 것", MODEL, "order_id"))
        .done()?;
    b.extend(entry::MODEL)
        .field("trouble_ids", one2many("증거와 다른 것", MODEL, "entry_id"))
        .done()
}

/// What isn't over.
pub(super) fn is_there() -> Domain {
    field("state").is_in([OPEN, KNOWN])
}

fn know(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.sudo(|tx| tx.write(MODEL, ids, vals! { "state" => KNOWN }))?;
    Ok(Outcome::Done)
}

/// Writes down what was found of these kinds, and ends what isn't found any more. Gives how many there are now.
pub(crate) fn settle(tx: &mut Tx, company: i64, of: &[What], found: &[Found]) -> Res<usize> {
    let codes: Vec<String> = of.iter().map(|what| code(*what).to_string()).collect();
    let before = field("company_id")
        .eq(company)
        .and(field("what").is_in(codes))
        .and(is_there());
    let mut left = Vec::new();
    for id in tx.search(MODEL, before)? {
        left.push((
            tx.text(MODEL, id, "what")?,
            tx.text(MODEL, id, "about")?,
            id,
        ));
    }
    let mut made = Vec::new();
    for one in found.iter().take(MOST) {
        let what = code(one.what);
        let known = left
            .iter()
            .position(|(kind, about, _)| kind == what && *about == one.about);
        match known {
            Some(place) => {
                left.swap_remove(place);
            }
            None => made.push(add(tx, company, one)?),
        }
    }
    // With too many to write them all down, one that isn't among them may still be there.
    if found.len() <= MOST {
        for (_, _, id) in left {
            let vals = vals! { "state" => OVER, "ended" => tx.now() };
            tx.write(MODEL, &[id], vals)?;
        }
    }
    if let Some(first) = made.first() {
        tell(
            tx,
            company,
            MODEL,
            *first,
            &format!("증거와 다른 것 {}건을 살펴보기", made.len()),
        )?;
    }
    Ok(found.len())
}

/// One more, whatever was found before.
pub(crate) fn add_one(tx: &mut Tx, company: i64, one: &Found) -> Res<()> {
    let known = field("company_id")
        .eq(company)
        .and(field("what").eq(code(one.what)))
        .and(field("about").eq(one.about.as_str()))
        .and(is_there());
    if tx.find(MODEL, known)?.is_none() {
        let made = add(tx, company, one)?;
        tell(tx, company, MODEL, made, "증거와 다른 것 1건을 살펴보기")?;
    }
    Ok(())
}

fn add(tx: &mut Tx, company: i64, one: &Found) -> Res<i64> {
    let mut vals = vals! {
        "company_id" => company, "what" => code(one.what), "about" => one.about.as_str(),
        "detail" => one.detail.as_str(), "evidence_id" => one.evidence, "found" => tx.now(),
    };
    if let Some((name, id)) = one.document {
        vals.put(name, id);
    }
    tx.create(MODEL, vals)
}

/// Gives the person of the company something to do. If they may not see it any more, it is only on the list.
pub(crate) fn tell(tx: &mut Tx, company: i64, model: &str, id: i64, what: &str) -> Res<()> {
    let Some(watch) = watch::of(tx, company)? else {
        return Ok(());
    };
    if let Some(user) = tx.link(watch::MODEL, watch, "person_id")? {
        let task = Task {
            user,
            what: what.to_string(),
            due: tx.today(),
        };
        // It is refused before anything is written.
        match tx.add_activity(model, id, &task) {
            Ok(_) | Err(mbase::Error::Invalid(_)) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}
