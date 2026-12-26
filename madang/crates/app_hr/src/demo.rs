//! The people of the invented company. Everything in it is made up.

mod ad;

use crate::{department, employee};
use app_base::user;
use mbase::{Error, Res};
use mkernel::*;

/// Name, the department above.
const DEPARTMENTS: &[(&str, &str)] = &[
    ("경영지원부", ""),
    ("회계팀", "경영지원부"),
    ("구매팀", "경영지원부"),
    ("영업부", ""),
    ("영업1팀", "영업부"),
    ("물류부", ""),
];

struct Person {
    name: &'static str,
    code: &'static str,
    department: &'static str,
    title: &'static str,
    grade: &'static str,
    boss: &'static str,
    /// How many days ago the person started.
    days: i32,
    /// Nothing if the person has no account, or the module that makes it isn't there.
    login: &'static str,
}

/// Bosses stand before their people.
const PEOPLE: &[Person] = &[
    person("나대표", "M001", "", "대표이사", "", "", 3000, "director"),
    person(
        "정팀장",
        "M002",
        "영업부",
        "영업부장",
        "부장",
        "나대표",
        2400,
        "manager",
    ),
    person(
        "최회계",
        "M003",
        "회계팀",
        "회계팀장",
        "차장",
        "나대표",
        2100,
        "account",
    ),
    person(
        "이구매",
        "M004",
        "구매팀",
        "구매 담당",
        "과장",
        "나대표",
        1500,
        "purchase",
    ),
    person(
        "박창고",
        "M005",
        "물류부",
        "창고장",
        "과장",
        "나대표",
        1300,
        "stock",
    ),
    person(
        "김영업",
        "M006",
        "영업1팀",
        "영업 담당",
        "대리",
        "정팀장",
        900,
        "sales",
    ),
    person(
        "윤상담",
        "M007",
        "영업1팀",
        "상담 담당",
        "사원",
        "정팀장",
        300,
        "sales2",
    ),
    person(
        "한포장",
        "M008",
        "물류부",
        "포장 담당",
        "사원",
        "박창고",
        700,
        "",
    ),
    person(
        "오배송",
        "M009",
        "물류부",
        "배송 담당",
        "사원",
        "박창고",
        450,
        "",
    ),
];

/// Who leads a department.
const HEADS: &[(&str, &str)] = &[
    ("경영지원부", "나대표"),
    ("회계팀", "최회계"),
    ("영업부", "정팀장"),
    ("물류부", "박창고"),
];

/// Somebody who left, so that the list of the former ones isn't empty.
const LEFT: &str = "오배송";

#[expect(clippy::too_many_arguments, reason = "a row of the table above")]
const fn person(
    name: &'static str,
    code: &'static str,
    department: &'static str,
    title: &'static str,
    grade: &'static str,
    boss: &'static str,
    days: i32,
    login: &'static str,
) -> Person {
    Person {
        name,
        code,
        department,
        title,
        grade,
        boss,
        days,
        login,
    }
}

/// Fills a new installation once, with the demo of `app_base` below it. It comes after the demos that make users.
pub fn load(tx: &mut Tx) -> Res<()> {
    app_base::demo::load(tx)?;
    tx.seed_once("hr.demo", fill)?;
    ad::load(tx)
}

/// An employee by name.
pub fn employee(tx: &mut Tx, name: &str) -> Res<i64> {
    by_name(tx, employee::MODEL, name)
}

fn by_name(tx: &mut Tx, model: &str, name: &str) -> Res<i64> {
    let found = tx.find(model, field("name").eq(name))?;
    found.ok_or_else(|| Error::Bug(format!("the demo has no {model} {name}")))
}

/// Nothing for an empty name.
fn maybe(tx: &mut Tx, model: &str, name: &str) -> Res<Option<i64>> {
    if name.is_empty() {
        return Ok(None);
    }
    Ok(Some(by_name(tx, model, name)?))
}

fn fill(tx: &mut Tx) -> Res<()> {
    for (name, above) in DEPARTMENTS {
        let above = maybe(tx, department::MODEL, above)?;
        tx.create(
            department::MODEL,
            vals! { "name" => *name, "parent_id" => above },
        )?;
    }
    for person in PEOPLE {
        make(tx, person)?;
    }
    for (name, head) in HEADS {
        let (place, head) = (
            by_name(tx, department::MODEL, name)?,
            by_name(tx, employee::MODEL, head)?,
        );
        tx.set(department::MODEL, place, "manager_id", head)?;
    }
    let gone = employee(tx, LEFT)?;
    let day = tx.today().add_days(-20)?;
    tx.run_action(employee::MODEL, "leave", &[gone], &vals! { "date" => day })?;
    Ok(())
}

fn make(tx: &mut Tx, person: &Person) -> Res<()> {
    let account = tx.find(user::MODEL, field("login").eq(person.login))?;
    let vals = vals! {
        "name" => person.name,
        "code" => person.code,
        "department_id" => maybe(tx, department::MODEL, person.department)?,
        "title" => person.title,
        "grade" => person.grade,
        "manager_id" => maybe(tx, employee::MODEL, person.boss)?,
        "hired_on" => tx.today().add_days(0i32.saturating_sub(person.days))?,
        "user_id" => account,
        "email" => match account {
            Some(_) => format!("{}@mosang.example", person.login),
            None => String::new(),
        },
    };
    tx.create(employee::MODEL, vals)?;
    Ok(())
}
