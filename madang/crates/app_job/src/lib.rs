//! Projects that a company is hired for, what each piece of their work may cost, what it does cost, and what it will have
//! cost in the end. A project is split into elements, and the lines of orders, transfers and entries say which element
//! they are for. This module stands behind the sales, the purchases and the books, and none of them knows it. What was
//! spent is not kept here: it is the sum of the posted lines of the ledger. `API.md` lists the models, the functions and
//! what always holds.

mod axis;
pub mod budget;
pub mod claim;
pub mod control;
pub mod cost;
pub mod demo;
pub mod element;
pub mod forecast;
pub mod job;
mod kind;
pub mod outlook;
pub mod overrun;
pub mod progress;
pub mod schedule;
mod screens;
mod seal;
pub mod site;
pub mod snapshot;
pub mod time;

use app_base::{USER as EVERYBODY, user};
use mbase::{Error, Res};
use mkernel::*;
use mui::Module;

pub use axis::OF;

pub const MODULE: Module = Module {
    models: register,
    screens: screens::screens,
    admin: screens::admin,
};

/// Sees the elements of the projects that they work on, and no amounts.
pub const USER: &str = "job.user";
/// Is in charge of projects, and sees what those cost.
pub const OWNER: &str = "job.owner";
/// Sees all projects of the company and what they cost, and approves the budgets and what exceeds them.
pub const MANAGER: &str = "job.manager";

/// Who writes the documents that a line for a project may stand on, and so has to be able to choose one.
const WRITERS: [&str; 4] = [
    app_purchase::USER,
    app_crm::OWN,
    app_stock::USER,
    app_account::READER,
];

pub fn register(b: &mut Builder) -> Res<()> {
    // Not only "프로젝트": a module from a file may have groups of that name, and people choose groups by their names.
    b.group(USER, "수주 프로젝트", &[EVERYBODY]);
    b.group(OWNER, "수주 프로젝트 책임", &[USER]);
    b.group(MANAGER, "수주 프로젝트 관리", &[OWNER]);
    kind::register(b)?;
    job::register(b)?;
    element::register(b)?;
    axis::register(b)?;
    site::register(b)?;
    budget::register(b)?;
    progress::register(b)?;
    schedule::register(b)?;
    time::register(b)?;
    outlook::register(b)?;
    cost::register(b)?;
    overrun::register(b)?;
    control::register(b)?;
    claim::register(b)?;
    snapshot::register(b)?;
    b.seed(seed);
    Ok(())
}

fn seed(tx: &mut Tx) -> Res<()> {
    kind::seed(tx)?;
    site::seed(tx)?;
    control::seed(tx)?;
    user::explain_groups(
        tx,
        &[
            (
                USER,
                "맡은 프로젝트의 작업과 일정을 보고, 진척과 자기 시간을 적습니다. 금액은 보이지 않습니다.",
            ),
            (
                OWNER,
                "책임자인 프로젝트를 만들고 작업, 예산, 일정을 나누며, 그 원가와 예상 이익을 보고 기성을 청구합니다.",
            ),
            (
                MANAGER,
                "회사의 모든 프로젝트와 그 금액을 봅니다. 실행예산과 예산을 넘는 발주를 승인하고 직급의 표준 단가를 정합니다.",
            ),
        ],
    )?;
    tx.seed_once("job.admin", admin)
}

fn admin(tx: &mut Tx) -> Res<()> {
    user::give_admin(tx, &[MANAGER])
}

fn refuse(text: &str) -> Error {
    Error::Invalid(text.to_string())
}

fn must<T>(value: Option<T>, what: &str) -> Res<T> {
    value.ok_or_else(|| Error::Invalid(format!("'{what}'이(가) 비어 있습니다.")))
}
