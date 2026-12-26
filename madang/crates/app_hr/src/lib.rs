//! The people who work here and their departments. An employee is not a user: many never log in, and an account ends
//! while what is known about the person stays. `API.md` lists what later modules need.

pub mod demo;
pub mod department;
pub mod directory;
pub mod employee;
mod home;

use app_base::{SYSTEM, USER, user};
use mbase::{Error, Res};
use mkernel::{Builder, Tx};
use mui::{Module, Screens};

pub const MODULE: Module = Module {
    models: register,
    screens,
    admin,
};

/// Sees everything about the people, also those who left, and corrects it.
pub const HR: &str = "hr.user";
/// Also takes people in, lets them go, and arranges the departments.
pub const MANAGER: &str = "hr.manager";

/// The place of the lists: below "기준 정보" in the office, and a stage of its own at the administration.
pub(crate) const PEOPLE: &str = "base.people";

pub fn register(b: &mut Builder) -> Res<()> {
    b.group(HR, "인사", &[USER]);
    b.group(MANAGER, "인사 관리", &[HR]);
    department::register(b)?;
    employee::register(b)?;
    directory::register(b)?;
    b.seed(seed);
    Ok(())
}

/// What is decided at the administration: who gets an account, and what a directory may do.
pub fn admin(s: &mut Screens) {
    employee::admin(s);
    directory::admin(s);
}

pub fn screens(s: &mut Screens) {
    employee::screens(s);
    department::screens(s);
    directory::screens(s);
    home::screens(s);
}

fn seed(tx: &mut Tx) -> Res<()> {
    user::explain_groups(
        tx,
        &[
            (
                HR,
                "사번, 직급, 입사일과 퇴사일까지 보고 고칩니다. 떠난 사람도 봅니다.",
            ),
            (
                MANAGER,
                "사원을 더하고, 퇴사를 처리하고, 부서를 정합니다. 퇴사한 사람의 계정도 막습니다.",
            ),
        ],
    )?;
    tx.seed_once("hr.admin", make_admin)
}

fn make_admin(tx: &mut Tx) -> Res<()> {
    user::give_admin(tx, &[MANAGER])
}

/// Who may see which account belongs to an employee.
pub(crate) const KNOW_ACCOUNTS: &[&str] = &[HR, SYSTEM];

pub(crate) fn refuse(text: &str) -> Error {
    Error::Invalid(text.to_string())
}
