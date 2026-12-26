//! Employees, from the day they start to the day they leave. Nothing here is about their private life: no birthday, no
//! home address, no private telephone.

mod account;
mod leave;
mod screens;

pub(crate) use account::must_work_in;
pub(crate) use leave::{companies_of, keep_companies};
pub(crate) use screens::{admin, screens};

use crate::{HR, KNOW_ACCOUNTS, MANAGER, department, refuse};
use app_base::{SYSTEM, USER};
use mbase::{Error, Res};
use mkernel::*;

pub const MODEL: &str = "hr.employee";

const STATES: [(&str, &str); 2] = [("working", "재직"), ("left", "퇴사")];

/// Those who work here now: `many2one("상사", employee::MODEL).limit_to(employee::working())`.
pub fn working() -> Domain {
    field("state").eq("working")
}

pub(crate) fn lost_boss() -> Domain {
    working().and(field("manager_id.state").eq("left"))
}

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "사원")
        .field("name", text("이름").required().tracked())
        .field(
            "code",
            text("사번").indexed().no_copy().groups(&[HR]).tracked(),
        )
        .field(
            "company_id",
            many2one("회사", "res.company")
                .required()
                .default(my_company())
                .tracked(),
        )
        .field(
            "department_id",
            many2one("부서", department::MODEL)
                .limit_to(field("active").eq(true))
                .check_company()
                .on_delete_restrict()
                .tracked(),
        )
        .field("title", text("직책").tracked())
        .field("grade", text("직급").groups(&[HR]).tracked())
        .field(
            "manager_id",
            many2one("상사", MODEL)
                .limit_to(working())
                .check_company()
                .tracked(),
        )
        .field("report_ids", one2many("팀원", MODEL, "manager_id"))
        .field("email", text("회사 이메일").no_copy())
        .field("phone", text("회사 전화").no_copy())
        .field("hired_on", date("입사일").no_copy().groups(&[HR]).tracked())
        .field(
            "left_on",
            date("퇴사일").readonly().no_copy().groups(&[HR]).tracked(),
        )
        .field(
            "state",
            choice("상태", &STATES)
                .default("working")
                .required()
                .readonly()
                .no_copy()
                .tracked(),
        )
        .field(
            "user_id",
            many2one("계정", "res.users")
                .readonly()
                .no_copy()
                .on_delete_restrict()
                .groups(KNOW_ACCOUNTS)
                .tracked(),
        )
        .order("name, id")
        .search_by(&["name", "code", "email", "phone"])
        .unique(
            &["company_id", "code"],
            "'사번'이 같은 사원이 이미 있습니다. 퇴사한 사원도 확인해 주십시오.",
        )
        .unique_when(
            &["company_id", "user_id"],
            field("user_id").is_set(),
            "이 계정은 이미 다른 사원의 것입니다. 퇴사한 사원도 확인해 주십시오.",
        )
        .constraint(&["manager_id"], check_boss)
        .constraint(&["hired_on", "left_on", "state"], check_days)
        .constraint(&["company_id"], check_company)
        .constraint(&["state", "department_id"], check_department)
        // A note may say why somebody left, and that is not for every colleague.
        .history_for(&[HR])
        .permit(USER, "r", working())
        .permit(HR, "ru", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .permit(SYSTEM, "r", Domain::All)
        .restrict("crud", in_my_companies())
        // Only what was written by mistake goes away. Who had an account or worked here stays.
        .restrict("d", working().and(field("user_id").is_empty()).trusted())
        .done()?;
    leave::register(b)?;
    account::register(b)
}

/// Longer circles do no harm, since nothing follows them.
fn check_boss(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.link(MODEL, *id, "manager_id")? == Some(*id) {
            return Err(refuse("'상사'는 자기 자신일 수 없습니다."));
        }
    }
    Ok(())
}

fn check_days(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let has_left = tx.text(MODEL, *id, "state")? == "left";
        let (hired, left) = (
            tx.date(MODEL, *id, "hired_on")?,
            tx.date(MODEL, *id, "left_on")?,
        );
        if has_left != left.is_some() {
            return Err(refuse("'퇴사일'은 퇴사한 사원에게만, 꼭 있어야 합니다."));
        }
        if let (Some(hired), Some(left)) = (hired, left)
            && hired > left
        {
            return Err(refuse("'입사일'은 퇴사일보다 뒤일 수 없습니다."));
        }
    }
    Ok(())
}

/// Somebody who comes back may have left a department that is no more.
fn check_department(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_lost = tx.text(MODEL, *id, "state")? == "working"
            && tx.link(MODEL, *id, "department_id")?.is_some()
            && !tx.flag(MODEL, *id, "department_id.active")?;
        if is_lost {
            return Err(refuse(
                "'부서'가 보관한 부서입니다. 사용 중인 부서로 옮기거나 비우십시오.",
            ));
        }
    }
    Ok(())
}

/// The people below somebody, the departments that somebody leads and the account belong to one company.
fn check_company(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let company = tx.link(MODEL, *id, "company_id")?;
        for person in tx.links(MODEL, *id, "report_ids")? {
            if tx.link(MODEL, person, "company_id")? != company {
                return Err(refuse(
                    "'회사'는 이 사원을 상사로 둔 사원이 있는 동안 바꿀 수 없습니다.",
                ));
            }
        }
        let led = Query::new(field("manager_id").eq(*id)).archived();
        for led in tx.page(department::MODEL, &led)? {
            if tx.link(department::MODEL, led, "company_id")? != company {
                return Err(refuse(
                    "'회사'는 이 사원이 부서장인 부서가 있는 동안 바꿀 수 없습니다.",
                ));
            }
        }
        if let (Some(user), Some(company)) = (tx.link(MODEL, *id, "user_id")?, company) {
            account::must_work_in(tx, user, company)?;
        }
    }
    Ok(())
}

pub(crate) fn only_one(ids: &[i64]) -> Res<i64> {
    match ids {
        [id] => Ok(*id),
        _ => Err(Error::Invalid("한 사람씩 처리해 주십시오.".to_string())),
    }
}
