//! Who has said yes to an evidence, and how. A customer signs with a passkey: their device signs the hash of the very bytes
//! that it has shown. Here is checked that the device was asked for just that, at the right place, and that it has asked for
//! the face or the finger of the person. Whether the signature fits the key is for the program of `service`, since what that
//! takes isn't in Madang. Without a passkey a customer clicks, and then there is only our word for it.

use super::{Kind, MODEL as EVIDENCE, kind_of, service};
use crate::{key, member, refuse};
use app_crm::{MANAGER, OWN};
use mbase::crypto::{from_base64url, from_hex, sha256, to_base64url};
use mbase::{Error, Json, Res};
use mkernel::*;

pub const MODEL: &str = "commerce.signature";
const KEY: &str = "key";
const CLICK: &str = "click";
const WAITING: &str = "waiting";
const GOOD: &str = "good";
const BAD: &str = "bad";
/// Of what a device says, in letters of base64url.
const LONGEST: usize = 4000;
/// The bits in what the device says: somebody was there, and it has made sure who.
const WAS_THERE: u8 = 1;
const WAS_KNOWN: u8 = 4;
/// Where those bits are: after the hash of the place.
const BITS: usize = 32;

pub(super) const AGREEMENTS: [(&str, &str); 6] = [
    ("none", "아직 없음"),
    ("again", "다시 확인을 기다림"),
    (CLICK, "서명 없이 확인"),
    (WAITING, "서명을 확인하는 중"),
    (GOOD, "서명함"),
    (BAD, "서명이 맞지 않음"),
];

pub(crate) fn label(agreement: &str) -> &'static str {
    let found = AGREEMENTS.iter().find(|(code, _)| *code == agreement);
    found.map_or("", |(_, label)| *label)
}

pub(super) fn register(b: &mut Builder) -> Res<()> {
    let owners = [(key::CUSTOMER, "고객"), (key::SELLER, "우리")];
    let ways = [(KEY, "열쇠로 서명"), (CLICK, "서명 없이 확인")];
    let states = [(WAITING, "확인하는 중"), (GOOD, "맞음"), (BAD, "맞지 않음")];
    b.model(MODEL, "증거의 서명")
        .field(
            "evidence_id",
            many2one("증거", EVIDENCE).required().on_delete_restrict(),
        )
        .field("owner", choice("누가", &owners).required())
        .field("way", choice("방법", &ways).required())
        .field("state", choice("상태", &states).required().indexed())
        .field(
            "member_id",
            many2one("사람", member::MODEL).on_delete_restrict(),
        )
        .field("key_id", many2one("열쇠", key::MODEL).on_delete_restrict())
        // What a device says around the hash, and has signed with it.
        .field("device", multiline("기기가 말한 것").groups(&[]))
        .field("client", multiline("브라우저가 말한 것").groups(&[]))
        .field("signature", multiline("서명").groups(&[]))
        .field("made", datetime("때").required())
        .field("name", related("문서", "evidence_id.number").stored())
        .title("name")
        .order("id")
        .on_change(
            &[
                "evidence_id",
                "owner",
                "way",
                "member_id",
                "key_id",
                "device",
                "client",
                "signature",
                "made",
            ],
            keep,
        )
        .on_delete(keep)
        .permit(MANAGER, "r", Domain::All)
        .permit(OWN, "r", field("evidence_id").allows(Access::Read))
        .restrict("r", field("evidence_id.company_id").is_in(my_companies()))
        .done()
}

fn keep(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !tx.is_new(MODEL, *id)? {
            return Err(refuse("서명은 바꾸거나 지울 수 없습니다."));
        }
    }
    Ok(())
}

/// The customer's own, but for what didn't fit.
fn of_customer(evidence: i64) -> Domain {
    field("evidence_id")
        .eq(evidence)
        .and(field("owner").eq(key::CUSTOMER))
}

pub(super) fn is_agreed(tx: &mut Tx, evidence: i64) -> Res<bool> {
    let fit = of_customer(evidence).and(field("state").ne(BAD));
    Ok(tx.find(MODEL, fit)?.is_some())
}

/// The best that there is.
pub(super) fn agreement(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut best = match (
            kind_of(tx, *id)?.is_for_customer(),
            tx.flag(EVIDENCE, *id, "is_again")?,
        ) {
            (false, _) => "",
            (true, true) => "again",
            (true, false) => "none",
        };
        for own in tx.links(EVIDENCE, *id, "signature_ids")? {
            if tx.text(MODEL, own, "owner")? != key::CUSTOMER {
                continue;
            }
            let way = tx.text(MODEL, own, "way")?;
            let state = tx.text(MODEL, own, "state")?;
            let (now, is_better) = match (way.as_str(), state.as_str()) {
                (CLICK, _) => (CLICK, !matches!(best, GOOD | WAITING)),
                (_, GOOD) => (GOOD, true),
                (_, WAITING) => (WAITING, best != GOOD),
                _ => (BAD, matches!(best, "none" | "again")),
            };
            if is_better {
                best = now;
            }
        }
        tx.assign(EVIDENCE, *id, "agreement", best)?;
    }
    Ok(())
}

/// Somebody has pressed the button and nothing more.
pub(crate) fn click(tx: &mut Tx, evidence: i64, member: i64) -> Res<()> {
    let known = of_customer(evidence).and(field("member_id").eq(member));
    if tx.find(MODEL, known)?.is_some() {
        return Ok(());
    }
    let vals = vals! {
        "evidence_id" => evidence, "owner" => key::CUSTOMER, "way" => CLICK, "state" => GOOD,
        "member_id" => member, "made" => tx.now(),
    };
    tx.create(MODEL, vals)?;
    Ok(())
}

/// What a device gives back.
pub(crate) struct Signed<'a> {
    /// As the device calls the key.
    pub credential: &'a str,
    pub device: &'a str,
    pub client: &'a str,
    pub signature: &'a str,
}

/// Keeps it, with the state that it still has to be checked with the key.
pub(crate) fn with_key(tx: &mut Tx, evidence: i64, member: i64, signed: &Signed) -> Res<()> {
    let unfit = || refuse("이 서명은 이 문서의 것이 아닙니다. 다시 서명해 주십시오.");
    let all = [signed.device, signed.client, signed.signature];
    if !all.iter().all(|it| key::is_plain(it, LONGEST)) {
        return Err(unfit());
    }
    let own = field("member_id")
        .eq(member)
        .and(field("state").eq(key::USED))
        .and(field("credential").eq(signed.credential));
    let Some(own) = tx.find(key::MODEL, own)? else {
        return Err(refuse("등록하지 않은 열쇠입니다."));
    };
    let place = tx.text(key::MODEL, own, "place")?;
    let hash = from_hex(&tx.text(EVIDENCE, evidence, "hash")?)?;
    let client = from_base64url(signed.client).ok_or_else(unfit)?;
    let client = String::from_utf8(client).map_err(|_| unfit())?;
    let client = Json::parse(&client).map_err(|_| unfit())?;
    let device = from_base64url(signed.device).ok_or_else(unfit)?;
    if !asked_for(&client, &to_base64url(&hash), &place) || !was_sure(&device, &place) {
        return Err(unfit());
    }
    let known = of_customer(evidence)
        .and(field("key_id").eq(own))
        .and(field("state").ne(BAD));
    if tx.find(MODEL, known)?.is_some() {
        return Ok(());
    }
    let vals = vals! {
        "evidence_id" => evidence, "owner" => key::CUSTOMER, "way" => KEY, "state" => WAITING,
        "member_id" => member, "key_id" => own, "device" => signed.device,
        "client" => signed.client, "signature" => signed.signature, "made" => tx.now(),
    };
    tx.create(MODEL, vals)?;
    Ok(())
}

/// Whether the browser has passed on just this hash, for a page of this place.
fn asked_for(client: &Json, hash: &str, place: &str) -> bool {
    let said = |name: &str| client.get(name).and_then(Json::as_str).unwrap_or_default();
    let host = said("origin")
        .split_once("://")
        .map_or("", |(_, rest)| rest.split(':').next().unwrap_or_default());
    let is_there = host == place
        || host
            .strip_suffix(place)
            .is_some_and(|front| front.ends_with('.'));
    let is_inside = client.get("crossOrigin").and_then(Json::as_bool) == Some(true);
    said("type") == "webauthn.get" && said("challenge") == hash && is_there && !is_inside
}

/// Whether the device has made sure of its owner, for this place.
fn was_sure(device: &[u8], place: &str) -> bool {
    let bits = device.get(BITS).copied().unwrap_or_default();
    device.get(..BITS) == Some(sha256(place.as_bytes()).as_slice())
        && bits & WAS_THERE != 0
        && bits & WAS_KNOWN != 0
}

/// Ours, once for each evidence and key.
pub(super) fn ours(tx: &mut Tx, evidence: i64, own: i64, signature: &str) -> Res<()> {
    if !key::is_plain(signature, LONGEST) {
        return Err(refuse("서명을 읽을 수 없습니다."));
    }
    let known = field("evidence_id")
        .eq(evidence)
        .and(field("key_id").eq(own));
    if tx.find(MODEL, known)?.is_some() {
        return Ok(());
    }
    let vals = vals! {
        "evidence_id" => evidence, "owner" => key::SELLER, "way" => KEY, "state" => GOOD,
        "key_id" => own, "signature" => signature, "made" => tx.now(),
    };
    tx.create(MODEL, vals)?;
    Ok(())
}

/// Those of customers that nobody has checked with the key yet, as the program needs them.
pub(super) fn waiting(tx: &mut Tx, company: i64) -> Res<Vec<Json>> {
    let own = field("state")
        .eq(WAITING)
        .and(field("evidence_id.company_id").eq(company));
    let query = Query::new(own).order("id").page(0, service::MOST);
    let mut found = Vec::new();
    for id in tx.page(MODEL, &query)? {
        found.push(Json::obj(vec![
            ("id", Json::from(id)),
            (
                "hash",
                super::words(&tx.text(MODEL, id, "evidence_id.hash")?),
            ),
            (
                "algorithm",
                super::words(&tx.text(MODEL, id, "key_id.algorithm")?),
            ),
            (
                "public",
                super::words(&tx.text(MODEL, id, "key_id.public")?),
            ),
            ("device", super::words(&tx.text(MODEL, id, "device")?)),
            ("client", super::words(&tx.text(MODEL, id, "client")?)),
            ("signature", super::words(&tx.text(MODEL, id, "signature")?)),
        ]));
    }
    Ok(found)
}

/// What the program has found out. Gives the evidence.
pub(super) fn checked(tx: &mut Tx, company: i64, id: i64, is_good: bool) -> Res<i64> {
    let own = field("id")
        .eq(id)
        .and(field("state").eq(WAITING))
        .and(field("evidence_id.company_id").eq(company));
    let id = tx
        .find(MODEL, own)?
        .ok_or_else(|| refuse("확인을 기다리는 서명이 아닙니다."))?;
    tx.set(MODEL, id, "state", if is_good { GOOD } else { BAD })?;
    tx.link(MODEL, id, "evidence_id")?
        .ok_or_else(|| Error::Bug("a signature of nothing".to_string()))
}

/// The signatures of an evidence for a file, and the keys that they were made with.
pub(super) fn told(tx: &mut Tx, evidence: i64) -> Res<(Json, Vec<i64>)> {
    let mut all = Vec::new();
    let mut keys = Vec::new();
    for id in tx.search(MODEL, field("evidence_id").eq(evidence))? {
        let mut one = Vec::new();
        for name in ["owner", "way"] {
            one.push((name, super::words(&tx.text(MODEL, id, name)?)));
        }
        if let Some(made) = tx.datetime(MODEL, id, "made")? {
            one.push(("made", super::words(&super::utc(made)?)));
        }
        if let Some(own) = tx.link(MODEL, id, "key_id")? {
            keys.push(own);
            one.push(("key", super::words(&tx.text(key::MODEL, own, "print")?)));
            for name in ["device", "client", "signature"] {
                let said = tx.text(MODEL, id, name)?;
                if !said.is_empty() {
                    one.push((name, super::words(&said)));
                }
            }
        }
        all.push(Json::obj(one));
    }
    Ok((Json::Arr(all), keys))
}

/// Whether the customer may still say yes to it: to the last edition of something that counts.
pub(crate) fn is_open(tx: &mut Tx, evidence: i64) -> Res<bool> {
    let kind = kind_of(tx, evidence)?;
    if !kind.is_for_customer() || !tx.flag(EVIDENCE, evidence, "is_latest")? {
        return Ok(false);
    }
    if kind != Kind::Order {
        return Ok(true);
    }
    let said = super::said(tx, evidence)?;
    Ok(said.get(super::content::STATE).and_then(Json::as_str) == Some(super::content::CONFIRMED))
}
