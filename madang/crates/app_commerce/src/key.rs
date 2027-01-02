//! The keys that evidence is signed with. Here is only what everybody may know of them. Those of customers never leave
//! their devices, and ours is with the program of `evidence::service`.

use crate::evidence::{self, Kind};
use crate::{member, refuse};
use app_base::company;
use app_crm::MANAGER;
use mbase::crypto::{from_base64url, sha256, to_hex};
use mbase::{Error, Res};
use mkernel::*;

pub const MODEL: &str = "commerce.key";
pub(crate) const CUSTOMER: &str = "customer";
pub(crate) const SELLER: &str = "seller";
pub(crate) const USED: &str = "used";
const ENDED: &str = "ended";
/// What the tools can check. The names are those of JOSE.
const ALGORITHMS: [&str; 3] = ["ES256", "EdDSA", "RS256"];
/// Of a public key with its wrapping, and of the name that a device gives its key. In letters of base64url.
const LONGEST: usize = 2000;
/// A person with more devices than this is none.
const MOST: usize = 10;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let owners = [(CUSTOMER, "고객"), (SELLER, "우리")];
    let states = [(USED, "사용"), (ENDED, "쓰지 않음")];
    b.model(MODEL, "서명 열쇠")
        .field(
            "company_id",
            many2one("회사", company::MODEL)
                .required()
                .on_delete_restrict(),
        )
        .field("owner", choice("누구의", &owners).required())
        .field(
            "member_id",
            many2one("고객 계정", member::MODEL).on_delete_restrict(),
        )
        .field("algorithm", text("방식").required())
        .field("public", text("공개 열쇠").required())
        .field("print", text("지문").required().indexed())
        .field("credential", text("기기가 부르는 이름"))
        .field("place", text("쓰는 곳"))
        .field("state", choice("상태", &states).required().default(USED))
        .field("made", datetime("등록한 때").required())
        .title("print")
        .order("id desc")
        .unique(&["company_id", "print"], "이미 등록한 열쇠입니다.")
        .on_create(written)
        .on_change(
            &[
                "algorithm",
                "public",
                "credential",
                "place",
                "state",
                "member_id",
            ],
            written,
        )
        .on_delete(keep)
        .action(
            Action::new("end", "쓰지 않기", end_by_hand)
                .groups(&[MANAGER])
                .visible_when(field("state").eq(USED).and(field("owner").eq(CUSTOMER)))
                .ask("이 열쇠로는 더 서명하지 못하게 할까요? 지난 서명은 그대로 남습니다."),
        )
        .permit(MANAGER, "r", Domain::All)
        .restrict("r", in_my_companies())
        .done()
}

fn written(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        evidence::note(tx, Kind::Key, *id, "")?;
    }
    Ok(())
}

fn keep(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !tx.is_new(MODEL, *id)? {
            return Err(refuse(
                "서명 열쇠는 지울 수 없습니다. 쓰지 않기로 하십시오.",
            ));
        }
    }
    Ok(())
}

fn end_by_hand(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.sudo(|tx| end(tx, ids))?;
    Ok(Outcome::Done)
}

pub(crate) fn end(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    tx.write(MODEL, ids, vals! { "state" => ENDED })
}

/// The hash of the key itself, as every other program would write it.
fn print(public: &str) -> String {
    let key = from_base64url(public).unwrap_or_default();
    to_hex(&sha256(&key))
}

/// Those that a person still signs with.
pub(crate) fn of_member(tx: &mut Tx, member: i64) -> Res<Vec<i64>> {
    let own = field("member_id").eq(member).and(field("state").eq(USED));
    tx.search(MODEL, own)
}

/// What a key is told to be.
pub(crate) struct Claim<'a> {
    pub algorithm: &'a str,
    pub public: &'a str,
    pub credential: &'a str,
    pub place: &'a str,
}

/// Letters of base64url, of which there is at least one.
pub(crate) fn is_plain(text: &str, longest: usize) -> bool {
    !text.is_empty()
        && text.len() <= longest
        && text
            .chars()
            .all(|it| it.is_ascii_alphanumeric() || matches!(it, '-' | '_'))
}

impl Claim<'_> {
    fn check(&self) -> Res<()> {
        let is_name = self
            .place
            .chars()
            .all(|it| it.is_ascii_alphanumeric() || matches!(it, '-' | '.'));
        if !ALGORITHMS.contains(&self.algorithm)
            || !is_plain(self.public, LONGEST)
            || from_base64url(self.public).is_none()
            || (!self.credential.is_empty() && !is_plain(self.credential, LONGEST))
            || !is_name
            || self.place.len() > 253
        {
            return Err(refuse("이 열쇠는 쓸 수 없습니다."));
        }
        Ok(())
    }

    fn vals(&self, company: i64, owner: &str, tx: &Tx) -> Vals {
        vals! {
            "company_id" => company,
            "owner" => owner,
            "algorithm" => self.algorithm,
            "public" => self.public,
            "print" => print(self.public),
            "credential" => self.credential,
            "place" => self.place,
            "made" => tx.now(),
        }
    }
}

pub(crate) fn add(tx: &mut Tx, company: i64, member: i64, claim: &Claim) -> Res<i64> {
    claim.check()?;
    if claim.credential.is_empty() || claim.place.is_empty() {
        return Err(refuse("이 열쇠는 쓸 수 없습니다."));
    }
    if of_member(tx, member)?.len() >= MOST {
        return Err(Error::Invalid(format!(
            "서명 열쇠는 한 사람이 {MOST}개까지 씁니다. 쓰지 않는 것을 먼저 끊으십시오."
        )));
    }
    let vals = claim.vals(company, CUSTOMER, tx).set("member_id", member);
    tx.create(MODEL, vals)
}

/// Ours, as its program tells it. One that is known already stays what it is.
pub(crate) fn ours(tx: &mut Tx, company: i64, claim: &Claim) -> Res<i64> {
    claim.check()?;
    let known = field("company_id")
        .eq(company)
        .and(field("print").eq(print(claim.public)));
    match tx.find(MODEL, known)? {
        Some(known) if tx.text(MODEL, known, "owner")? == SELLER => Ok(known),
        Some(_) => Err(refuse("고객이 쓰는 열쇠입니다.")),
        None => {
            let vals = claim.vals(company, SELLER, tx);
            tx.create(MODEL, vals)
        }
    }
}
