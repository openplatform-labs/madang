//! Looks whether everything still fits: the chain in itself, and each document with its last evidence. It finds what somebody
//! has changed past Madang. Whoever makes the whole chain again is found by `service` and by the files of the customers.

use super::trouble::{Found, What, settle};
use super::{Kind, MODEL, content, hash, rules, watch};
use mbase::{Json, Res};
use mkernel::*;
use std::collections::{BTreeMap, BTreeSet};

const KINDS: [What; 5] = [
    What::Gap,
    What::Text,
    What::Chain,
    What::Document,
    What::Missing,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    pub evidence: usize,
    pub documents: usize,
    pub troubles: usize,
}

impl Report {
    pub fn told(&self) -> String {
        if self.troubles == 0 {
            return format!(
                "증거 {}건과 문서 {}건이 모두 맞습니다.",
                self.evidence, self.documents
            );
        }
        format!(
            "증거 {}건과 문서 {}건 가운데 맞지 않는 것이 {}건 있습니다. '증거와 다른 것'에서 살펴보십시오.",
            self.evidence, self.documents, self.troubles
        )
    }
}

/// For the start of the program: all companies that keep evidence.
pub fn all(tx: &mut Tx) -> Res<Vec<Report>> {
    if !tx.registry().has_model(MODEL) {
        return Ok(Vec::new());
    }
    let mut reports = Vec::new();
    for id in tx.search(watch::MODEL, field("since").is_set())? {
        if let Some(own) = tx.link(watch::MODEL, id, "company_id")? {
            reports.push(company(tx, own)?);
        }
    }
    Ok(reports)
}

/// The last edition of each document, as its number and the evidence.
type Last = BTreeMap<(Kind, i64), (i64, i64)>;

/// What came before an evidence.
struct Seen<'a> {
    previous: Option<&'a str>,
    hashes: &'a BTreeSet<String>,
    last: &'a Last,
}

/// What stands beside the bytes.
struct Link {
    hash: String,
    kind: Kind,
    subject: i64,
    edition: i64,
}

pub fn company(tx: &mut Tx, company: i64) -> Res<Report> {
    let mut found = Vec::new();
    let query = Query::new(field("company_id").eq(company)).order("no");
    let all = tx.page(MODEL, &query)?;
    let mut chain: BTreeMap<i64, String> = BTreeMap::new();
    let mut hashes: BTreeSet<String> = BTreeSet::new();
    let mut last = Last::new();
    let mut before = 0_i64;
    for id in &all {
        let no = tx.int(MODEL, *id, "no")?;
        let next = before.saturating_add(1);
        if no != next {
            found.push(Found {
                what: What::Gap,
                about: format!("{next}번"),
                detail: format!("{next}번부터 {}번까지 없습니다.", no.saturating_sub(1)),
                evidence: None,
                document: None,
            });
        }
        let seen = Seen {
            previous: chain.get(&no.saturating_sub(1)).map(String::as_str),
            hashes: &hashes,
            last: &last,
        };
        let (link, problems) = look(tx, *id, no, &seen)?;
        for (what, detail) in problems {
            found.push(Found {
                what,
                about: format!("{no}번"),
                detail: detail.to_string(),
                evidence: Some(*id),
                document: None,
            });
        }
        let known = last.entry((link.kind, link.subject)).or_insert((0, *id));
        if link.edition > known.0 {
            *known = (link.edition, *id);
        }
        hashes.insert(link.hash.clone());
        chain.insert(no, link.hash);
        before = no;
    }
    // The last of them may have been taken away together with what says which it was.
    let head = super::last_of(tx, company)?;
    if head.no != before || head.hash.as_ref() != chain.get(&before) {
        found.push(Found {
            what: What::Gap,
            about: "마지막".to_string(),
            detail: format!(
                "마지막 증거로 적어 둔 것은 {}번인데 {before}번이 마지막이거나 해시가 다릅니다.",
                head.no
            ),
            evidence: None,
            document: None,
        });
    }
    let documents = compare(tx, company, &last, &mut found)?;
    let troubles = settle(tx, company, &KINDS, &found)?;
    let report = Report {
        evidence: all.len(),
        documents,
        troubles,
    };
    if let Some(own) = watch::of(tx, company)? {
        let vals = vals! { "checked" => tx.now(), "result" => report.told() };
        tx.write(watch::MODEL, &[own], vals)?;
    }
    Ok(report)
}

/// One evidence in itself and with those before it.
fn look(tx: &mut Tx, id: i64, no: i64, seen: &Seen) -> Res<(Link, Vec<(What, &'static str)>)> {
    let text = tx.text(MODEL, id, "text")?;
    let link = Link {
        hash: tx.text(MODEL, id, "hash")?,
        kind: super::kind_of(tx, id)?,
        subject: tx.int(MODEL, id, "res_id")?,
        edition: tx.int(MODEL, id, "edition")?,
    };
    let mut problems = Vec::new();
    if hash(&text) != link.hash {
        problems.push((What::Text, "내용이 해시와 맞지 않습니다."));
    }
    let Ok(told) = Json::parse(&text) else {
        problems.push((What::Text, "내용을 읽을 수 없습니다."));
        return Ok((link, problems));
    };
    let said = |name: &str| told.get(name).and_then(Json::as_str);
    let is_same = said("format") == Some(super::FORMAT)
        && said("kind") == Some(link.kind.code())
        && told.get("no").and_then(Json::as_int) == Some(no)
        && told.get("edition").and_then(Json::as_int) == Some(link.edition)
        && said("reason") == Some(tx.text(MODEL, id, "reason")?.as_str());
    if !is_same {
        problems.push((What::Text, "내용이 옆에 적힌 것과 다릅니다."));
    }
    if said("previous") != seen.previous {
        problems.push((What::Chain, "바로 앞 증거의 해시가 다릅니다."));
    }
    let former = match seen.last.get(&(link.kind, link.subject)) {
        Some((_, former)) => Some(tx.text(MODEL, *former, "hash")?),
        None => None,
    };
    if said("former") != former.as_deref() {
        problems.push((What::Chain, "앞 판의 해시가 다릅니다."));
    }
    let deal = told.get("deal").and_then(Json::as_arr).unwrap_or_default();
    let fits = deal
        .iter()
        .all(|one| one.as_str().is_some_and(|it| seen.hashes.contains(it)));
    if !fits {
        problems.push((What::Chain, "같은 거래의 앞 증거를 찾을 수 없습니다."));
    }
    Ok((link, problems))
}

/// Each document with its last evidence, and those that should have one. Gives how many there were.
fn compare(tx: &mut Tx, company: i64, last: &Last, found: &mut Vec<Found>) -> Res<usize> {
    let mut count = 0_usize;
    for ((kind, subject), (_, id)) in last {
        // What the customer has said yes to stays, whatever has become of the order.
        if *kind == Kind::Quote {
            continue;
        }
        count = count.saturating_add(1);
        let number = tx.text(MODEL, *id, "number")?;
        let Ok(said) = super::said(tx, *id) else {
            // It can't be read, and that was found already.
            continue;
        };
        let is_there = tx.exists(kind.model(), *subject)?;
        let now = if is_there {
            content::document(tx, *kind, *subject)?
        } else {
            content::gone(&number)
        };
        if content::bare(&said) != content::bare(&now) {
            let names = rules::differing(&said, &now).join(", ");
            found.push(Found {
                what: What::Document,
                about: number,
                detail: if is_there {
                    format!("다른 것: {names}")
                } else {
                    "문서가 없어졌습니다.".to_string()
                },
                evidence: Some(*id),
                document: place(*kind, *subject).filter(|_| is_there),
            });
        }
    }
    for (kind, ids) in watch::counting(tx, company)? {
        for id in ids {
            if !last.contains_key(&(kind, id)) {
                count = count.saturating_add(1);
                found.push(Found {
                    what: What::Missing,
                    about: tx.text(kind.model(), id, "name")?,
                    detail: "확정한 문서인데 증거가 없습니다.".to_string(),
                    evidence: None,
                    document: place(kind, id),
                });
            }
        }
    }
    Ok(count)
}

/// Where a trouble leads to.
fn place(kind: Kind, id: i64) -> Option<(&'static str, i64)> {
    (kind != Kind::Key).then_some((kind.link(), id))
}
