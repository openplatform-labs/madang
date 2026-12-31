//! Someone who is in charge of a project, and the project. It has no documents yet, so the books are those of a company
//! without projects.

use crate::{EVERYBODY, MANAGER, OWNER, element, job, kind};
use app_base::{demo, user};
use mbase::{Error, Res};
use mkernel::*;

/// The work, and what it costs money for.
const WORK: &[(&str, &str)] = &[
    ("자재", "재료비"),
    ("제작 외주", "외주비"),
    ("설치", "노무비"),
    ("시운전과 경비", "경비"),
];

pub fn load(tx: &mut Tx) -> Res<()> {
    tx.seed_once("job.demo", fill)?;
    Ok(())
}

fn fill(tx: &mut Tx) -> Res<()> {
    let vals = vals! {
        "name" => "서납품", "login" => "project", "email" => "project@mosang.example",
    };
    let chief = tx.create(user::MODEL, vals)?;
    user::add_groups(tx, chief, &[EVERYBODY, OWNER])?;
    let director = demo::user(tx, "director")?;
    user::add_groups(tx, director, &[MANAGER])?;
    let today = tx.today();
    let vals = vals! {
        "name" => "포장 설비 납품",
        "partner_id" => demo::partner(tx, "DC07")?,
        "user_id" => chief,
        "date" => today,
        "due" => today.add_days(75)?,
    };
    let own = tx.create(job::MODEL, vals)?;
    for (name, spent_on) in WORK {
        let kind = tx.find(kind::MODEL, field("name").eq(*spent_on))?;
        let kind = kind.ok_or_else(|| Error::Bug(format!("the demo has no kind {spent_on}")))?;
        let vals = vals! { "job_id" => own, "name" => *name, "kind_id" => kind };
        tx.create(element::MODEL, vals)?;
    }
    Ok(())
}
