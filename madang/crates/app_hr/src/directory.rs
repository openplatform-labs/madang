//! Employees, accounts and rights that follow a directory such as AD. A program next to this one reads the directory and
//! sends all of it each time; what to do about it is decided here. `docs/EMPLOYEES.md` says why.

mod apply;
mod items;
mod link;
mod office;
pub mod plan;
mod receive;
mod rights;
mod run;
mod screens;
mod seal;
mod token;

pub(crate) use screens::{admin, screens};

pub use receive::{Kind, begin, finish, preview, take};
pub use run::End;
pub use token::{claimed, drop_tokens, groups, opens, sends};

use crate::employee;
use app_base::SYSTEM;
use mbase::Res;
use mkernel::*;

pub const MODEL: &str = "hr.directory";
pub const PERSON: &str = "hr.directory.person";
pub const RIGHT: &str = "hr.directory.group";
pub const RUN: &str = "hr.sync.run";
pub const ITEM: &str = "hr.sync.item";
const PART: &str = "hr.sync.part";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "사원 동기화")
        .field("name", text("이름").required().tracked())
        .field(
            "kind",
            choice("종류", &[("ad", "AD"), ("ldap", "LDAP")])
                .default("ad")
                .required(),
        )
        .field(
            "company_id",
            many2one("회사", "res.company")
                .required()
                .default(my_company())
                .help("AD가 회사를 알려 주지 않는 사람은 이 회사의 사원이 됩니다."),
        )
        .field(
            "account_group",
            text("계정 그룹의 ID").required().tracked().help(
                "이 AD 그룹에 든 사람만 계정을 받습니다. 이름이 아니라 objectGUID(OpenLDAP은 entryUUID)를 적습니다. 연결 프로그램의 groups 명령이 보여 줍니다.",
            ),
        )
        .field(
            "least",
            integer("저절로 줄이는 사람 수")
                .default(5)
                .tracked()
                .help("퇴사하거나 계정이나 권한을 잃는 사람이 이보다 많으면 승인을 기다립니다."),
        )
        .field(
            "percent",
            integer("또는 전체의 몇 %")
                .default(10)
                .tracked()
                .help("둘 가운데 큰 쪽까지 저절로 합니다."),
        )
        .field("last_success", datetime("마지막 성공").readonly().no_copy())
        .field(
            "held_mark",
            text("보류의 표시").groups(&[]).readonly().no_copy(),
        )
        .field("right_ids", one2many("권한 대응표", RIGHT, "directory_id"))
        .unique(&["name"], "'이름'이 같은 연결이 이미 있습니다.")
        .constraint(&["least", "percent"], check_limits)
        .constraint(&["account_group"], check_group)
        .logged()
        .permit(SYSTEM, "crud", Domain::All)
        .done()?;
    b.model(PERSON, "이어진 사원")
        .field(
            "directory_id",
            many2one("연결", MODEL).required().on_delete_cascade(),
        )
        .field("key", text("AD의 ID").required().indexed())
        .field(
            "employee_id",
            many2one("사원", employee::MODEL)
                .required()
                .on_delete_restrict(),
        )
        .field("missed", integer("이어서 안 보인 횟수"))
        .field("seal", multiline("AD에서 온 값").groups(&[]))
        .title("key")
        .unique(&["directory_id", "key"], "이미 이은 AD의 사람입니다.")
        .unique(&["employee_id"], "이미 AD와 이은 사원입니다.")
        .permit(SYSTEM, "r", Domain::All)
        .done()?;
    rights::register(b)?;
    run::register(b)?;
    items::register(b)?;
    seal::register(b)?;
    token::register(b)?;
    link::register(b)
}

fn check_limits(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let percent = tx.int(MODEL, *id, "percent")?;
        if tx.int(MODEL, *id, "least")? < 0 {
            return Err(crate::refuse("'저절로 줄이는 사람 수'는 0 이상입니다."));
        }
        if !(0..=100).contains(&percent) {
            return Err(crate::refuse("'또는 전체의 몇 %'는 0에서 100까지입니다."));
        }
    }
    Ok(())
}

fn check_group(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let group = tx.text(MODEL, *id, "account_group")?;
        if group != group.trim() {
            return Err(crate::refuse("'계정 그룹의 ID'의 앞뒤에 빈칸이 있습니다."));
        }
    }
    Ok(())
}
