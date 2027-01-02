//! What the program asks that keeps the hashes somewhere else and signs them. It gets no document: numbers and hashes are all
//! that it needs. `docs/CONNECTORS.md` says how it talks.

use super::trouble::{Found, What, add_one, settle};
use super::{MODEL, check, sign, watch, words};
use crate::{key, refuse};
use mbase::{Json, Res};
use mkernel::*;

pub(super) const NAME: &str = "evidence";
/// How many of each one answer has.
pub(super) const MOST: usize = 500;
/// How often everything is looked at while the program runs.
const CHECK_SECS: i64 = 24 * 3600;

pub(super) fn answer(tx: &mut Tx, company: i64, what: &str, body: &Json) -> Res<Json> {
    if !watch::is_on(tx, company)? {
        return Ok(Json::obj(vec![("on", Json::from(false))]));
    }
    match what {
        "who" => {
            let party = super::content::party(tx, app_base::company::MODEL, company)?;
            let mark = party.get("mark").cloned().unwrap_or(Json::Null);
            Ok(Json::obj(vec![("seller", mark)]))
        }
        "take" => take(tx, company, body),
        "key" => own_key(tx, company, body),
        "done" => done(tx, company, body),
        "same" => same(tx, company, body),
        "differs" => differs(tx, company, body),
        _ => Err(refuse("없는 일입니다.")),
    }
}

fn bad(name: &str) -> mbase::Error {
    refuse(&format!("요청의 '{name}'을(를) 읽을 수 없습니다."))
}

fn by_no(tx: &mut Tx, company: i64, no: i64) -> Res<Option<i64>> {
    let own = field("company_id").eq(company).and(field("no").eq(no));
    tx.find(MODEL, own)
}

/// `"after"`, the last number that the program has. Gives the hash that we have for it, and what comes after it.
fn take(tx: &mut Tx, company: i64, body: &Json) -> Res<Json> {
    let after = body.int("after").map_err(|_| bad("after"))?;
    let here = by_no(tx, company, after)?;
    let here = super::hash_of(tx, here)?;
    let later = field("company_id").eq(company).and(field("no").gt(after));
    let mut heads = Vec::new();
    for id in tx.page(MODEL, &Query::new(later).order("no").page(0, MOST))? {
        let previous = super::read(tx, id)?.get("previous").cloned();
        heads.push(Json::obj(vec![
            ("no", Json::from(tx.int(MODEL, id, "no")?)),
            ("hash", words(&tx.text(MODEL, id, "hash")?)),
            ("previous", previous.unwrap_or(Json::Null)),
        ]));
    }
    Ok(Json::obj(vec![
        ("on", Json::from(true)),
        ("here", here),
        ("heads", Json::Arr(heads)),
        ("signatures", Json::Arr(sign::waiting(tx, company)?)),
    ]))
}

/// `"algorithm"` and `"public"` of the key that it signs with. Gives the print of it.
fn own_key(tx: &mut Tx, company: i64, body: &Json) -> Res<Json> {
    let claim = key::Claim {
        algorithm: body.str("algorithm").map_err(|_| bad("algorithm"))?,
        public: body.str("public").map_err(|_| bad("public"))?,
        credential: "",
        place: "",
    };
    let own = key::ours(tx, company, &claim)?;
    Ok(Json::obj(vec![(
        "print",
        words(&tx.text(key::MODEL, own, "print")?),
    )]))
}

/// `"print"` of its key with `"signed"`, which are numbers, hashes and signatures; and `"checked"`, which says of signatures
/// of customers whether they fit.
fn done(tx: &mut Tx, company: i64, body: &Json) -> Res<Json> {
    let list = |name: &str| body.get(name).and_then(Json::as_arr).unwrap_or_default();
    let signed = list("signed");
    if !signed.is_empty() {
        let print = body.str("print").map_err(|_| bad("print"))?;
        let own = field("company_id")
            .eq(company)
            .and(field("owner").eq(key::SELLER))
            .and(field("print").eq(print));
        let own = tx
            .find(key::MODEL, own)?
            .ok_or_else(|| refuse("모르는 열쇠입니다."))?;
        for one in signed {
            let no = one.int("no").map_err(|_| bad("signed"))?;
            let hash = one.str("hash").map_err(|_| bad("signed"))?;
            let signature = one.str("signature").map_err(|_| bad("signed"))?;
            let evidence = by_no(tx, company, no)?.ok_or_else(|| refuse("없는 증거입니다."))?;
            if tx.text(MODEL, evidence, "hash")? != hash {
                return Err(refuse("서명한 해시가 여기의 것과 다릅니다."));
            }
            sign::ours(tx, evidence, own, signature)?;
        }
    }
    for one in list("checked") {
        let id = one.int("id").map_err(|_| bad("checked"))?;
        let is_good = one
            .get("good")
            .and_then(Json::as_bool)
            .ok_or_else(|| bad("checked"))?;
        let evidence = sign::checked(tx, company, id, is_good)?;
        if !is_good {
            let no = tx.int(MODEL, evidence, "no")?;
            let found = Found {
                what: What::Signature,
                about: format!("{no}번"),
                detail: "고객의 열쇠로 확인되지 않는 서명입니다.".to_string(),
                evidence: Some(evidence),
                document: None,
            };
            add_one(tx, company, &found)?;
        }
    }
    Ok(Json::obj(vec![]))
}

/// Up to `"no"` the program has the same hashes as we have.
fn same(tx: &mut Tx, company: i64, body: &Json) -> Res<Json> {
    let no = body.int("no").map_err(|_| bad("no"))?;
    settle(tx, company, &[What::Kept], &[])?;
    if let Some(own) = watch::of(tx, company)? {
        let vals = vals! { "compared" => tx.now(), "compared_no" => no };
        tx.write(watch::MODEL, &[own], vals)?;
        let due = match tx.datetime(watch::MODEL, own, "checked")? {
            Some(checked) => checked.add_secs(CHECK_SECS)? <= tx.now(),
            None => true,
        };
        if due {
            check::company(tx, company)?;
        }
    }
    Ok(Json::obj(vec![]))
}

/// From `"no"` on the program has other hashes. It doesn't sign any more until a person there has accepted ours.
fn differs(tx: &mut Tx, company: i64, body: &Json) -> Res<Json> {
    let no = body.int("no").map_err(|_| bad("no"))?;
    let evidence = by_no(tx, company, no)?;
    let found = Found {
        what: What::Kept,
        about: format!("{no}번"),
        detail: format!(
            "증거 프로그램이 따로 적어 둔 {no}번의 해시가 여기의 것과 다릅니다. 백업을 되돌린 적이 없으면 누가 증거를 통째로 다시 만든 것입니다."
        ),
        evidence,
        document: None,
    };
    add_one(tx, company, &found)?;
    Ok(Json::obj(vec![]))
}
