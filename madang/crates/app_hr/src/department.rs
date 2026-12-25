//! Departments, one below the other.

use crate::{MANAGER, PEOPLE, employee};
use app_base::{SYSTEM, USER};
use mbase::{Error, Res};
use mkernel::*;
use mui::*;

pub const MODEL: &str = "hr.department";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "부서")
        .field("name", text("이름").required().tracked())
        .field(
            "parent_id",
            many2one("상위 부서", MODEL)
                .limit_to(field("active").eq(true))
                .check_company()
                .on_delete_restrict()
                .tracked(),
        )
        .field("child_ids", one2many("하위 부서", MODEL, "parent_id"))
        .field(
            "full_name",
            text("전체 이름")
                .compute(full_name, &["name", "parent_id", "parent_id.full_name"])
                .stored()
                .recursive(),
        )
        .field(
            "manager_id",
            many2one("부서장", employee::MODEL)
                .limit_to(employee::working())
                .check_company()
                .tracked(),
        )
        .field(
            "company_id",
            many2one("회사", "res.company")
                .required()
                .default(my_company()),
        )
        .field(
            "employee_ids",
            one2many("사원", employee::MODEL, "department_id"),
        )
        .field("active", boolean("사용").default(true).tracked())
        .parent("parent_id")
        .title("full_name")
        .order("full_name, id")
        .search_by(&["full_name"])
        .unique(
            &["company_id", "name"],
            "'이름'이 같은 부서가 이미 있습니다. 보관한 부서도 확인해 주십시오.",
        )
        .constraint(&["active", "parent_id.active"], check_active)
        .constraint(&["company_id"], check_company)
        .logged()
        .permit(USER, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .permit(SYSTEM, "r", Domain::All)
        .restrict("crud", in_my_companies())
        .done()
}

fn full_name(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut name = tx.text(MODEL, *id, "name")?;
        if tx.link(MODEL, *id, "parent_id")?.is_some() {
            let above = tx.text(MODEL, *id, "parent_id.full_name")?;
            name = format!("{above} / {name}");
        }
        tx.assign(MODEL, *id, "full_name", name)?;
    }
    Ok(())
}

/// Nobody works in a department that is put away, and nothing in use stands below it.
fn check_active(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.flag(MODEL, *id, "active")? {
            let is_below_archived = tx.link(MODEL, *id, "parent_id")?.is_some()
                && !tx.flag(MODEL, *id, "parent_id.active")?;
            if is_below_archived {
                let name = tx.text(MODEL, *id, "name")?;
                return Err(Error::Invalid(format!(
                    "'{name}'의 상위 부서는 사용 중이어야 합니다."
                )));
            }
            continue;
        }
        let people = field("department_id").eq(*id).and(employee::working());
        let count = tx.count(employee::MODEL, people)?;
        if count > 0 {
            let name = tx.text(MODEL, *id, "name")?;
            return Err(Error::Invalid(format!(
                "'{name}'에 재직 중인 사원이 {count}명 있습니다. 먼저 다른 부서로 옮기십시오."
            )));
        }
    }
    Ok(())
}

/// What hangs on a department has to move first.
fn check_company(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let company = tx.link(MODEL, *id, "company_id")?;
        for child in tx.links(MODEL, *id, "child_ids")? {
            if tx.link(MODEL, child, "company_id")? != company {
                return Err(crate::refuse(
                    "'회사'는 하위 부서가 있는 동안 바꿀 수 없습니다.",
                ));
            }
        }
        for person in tx.links(MODEL, *id, "employee_ids")? {
            if tx.link(employee::MODEL, person, "company_id")? != company {
                return Err(crate::refuse("'회사'는 사원이 있는 동안 바꿀 수 없습니다."));
            }
        }
    }
    Ok(())
}

pub(crate) fn screens(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "부서")
            .stage(PEOPLE)
            .columns(&["full_name", "manager_id"])
            .column(Column::new("company_id").hide_narrow())
            .facet(Facet::new("lost_head", "부서장이 퇴사함", lost_head()))
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .new_button("새 부서")
            .empty("부서가 없습니다."),
    );
    s.form(
        FormView::new(MODEL)
            .facts(&["manager_id"])
            .warning(
                Tone::Warn,
                "부서장이 퇴사했습니다. 새 부서장을 정하십시오.",
                lost_head(),
            )
            .section(Section::new("main", "부서").fields(&[
                "name",
                "parent_id",
                "manager_id",
                "company_id",
            ]))
            .lines(
                Lines::new("child_ids", "하위 부서")
                    .columns(&["name", "manager_id"])
                    .when(field("child_ids").is_set())
                    .readonly(),
            )
            .lines(
                Lines::new("employee_ids", "사원")
                    .columns(&["name", "title", "phone", "email", "state"])
                    .readonly(),
            ),
    );
}

pub(crate) fn lost_head() -> Domain {
    field("manager_id.state").eq("left")
}
