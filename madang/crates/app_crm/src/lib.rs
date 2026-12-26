//! Chances to sell, from the first inquiry to the order or the loss. The sales teams and the rights of the people who
//! sell are here too, since `app_sale` builds on this crate. `API.md` lists what later modules need.

pub mod demo;
mod home;
pub mod lead;
pub mod lost_reason;
mod partner;
pub mod period;
mod report;
pub mod stage;
pub mod tag;
pub mod team;

use app_base::{COST, PARTNER_MANAGER, USER, user};
use mbase::{Error, Res};
use mkernel::{Builder, Domain, Tx, field};
use mui::{Module, Screens};

pub const MODULE: Module = Module {
    models: register,
    screens,
    admin: mui::no_screens,
};

/// Sees and changes the documents that are theirs or nobody's.
pub const OWN: &str = "sales.own";
/// Sees and changes the documents of everybody who sells.
pub const ALL: &str = "sales.all";
/// Also deletes them and looks after teams, stages and reasons.
pub const MANAGER: &str = "sales.manager";

/// The place of the lists that only a manager needs, below "기준 정보".
pub(crate) const SETUP: &str = "sales.setup";

pub fn register(b: &mut Builder) -> Res<()> {
    b.group(OWN, "본인 영업", &[USER]);
    b.group(ALL, "전체 영업", &[OWN]);
    b.group(MANAGER, "영업 관리", &[ALL, PARTNER_MANAGER, COST]);
    team::register(b)?;
    stage::register(b)?;
    tag::register(b)?;
    lost_reason::register(b)?;
    lead::register(b)?;
    partner::register(b)?;
    b.seed(seed);
    Ok(())
}

pub fn screens(s: &mut Screens) {
    lead::screens(s);
    report::screens(s);
    s.stage_group("base", SETUP, "영업 설정");
    team::screens(s);
    stage::screens(s);
    tag::screens(s);
    lost_reason::screens(s);
    partner::screens(s);
    home::screens(s);
}

/// The users who can own a document: `many2one("담당자", "res.users").limit_to(sellers())`.
pub fn sellers() -> Domain {
    let sells = field("group_ids.code").is_in([OWN, ALL, MANAGER]);
    field("active").eq(true).and(sells)
}

/// The documents of a model with `user_id` that `OWN` may see.
pub fn own_or_nobodys() -> Domain {
    field("user_id")
        .eq(mkernel::me())
        .or(field("user_id").is_empty())
}

fn seed(tx: &mut Tx) -> Res<()> {
    team::seed(tx)?;
    stage::seed(tx)?;
    lost_reason::seed(tx)?;
    user::explain_groups(
        tx,
        &[
            (OWN, "자기가 맡은 기회, 견적, 주문만 다룹니다."),
            (ALL, "모든 사람의 기회, 견적, 주문을 다룹니다."),
            (
                MANAGER,
                "영업팀, 단계, 태그를 정하고 문서를 지웁니다. 원가와 이익도 봅니다.",
            ),
        ],
    )?;
    tx.seed_once("sales.admin", make_admin)
}

fn make_admin(tx: &mut Tx) -> Res<()> {
    user::give_admin(tx, &[MANAGER])
}

pub(crate) fn refuse(text: &str) -> Error {
    Error::Invalid(text.to_string())
}
