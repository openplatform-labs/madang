//! The grades with their standard rates, and who is of which.

use crate::{MANAGER, OWNER, refuse};
use app_base::{company, limit};
use mbase::{Date, Dec, Error, Res};
use mkernel::*;

pub const GRADE: &str = "job.grade";
pub const RATE: &str = "job.rate";

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.model(GRADE, "직급과 표준 단가")
        .field("name", text("직급").required())
        .field("sequence", integer("순서").default(10))
        .field("active", boolean("사용").default(true))
        .field(
            "company_id",
            many2one("회사", company::MODEL)
                .required()
                .on_delete_restrict()
                .default(my_company()),
        )
        .field(
            "currency_id",
            related("통화", "company_id.currency_id").stored(),
        )
        .field(
            "user_ids",
            many2many("이 직급의 사람", "res.users").help(
                "이 사람들이 적은 시간은 이 직급의 단가로 셉니다. 한 사람은 한 직급에만 둡니다.",
            ),
        )
        .field("rate_ids", one2many("단가", RATE, "grade_id").copy())
        .order("sequence, id")
        .unique(
            &["company_id", "name"],
            "'직급'의 이름이 같은 것이 이미 있습니다.",
        )
        .private_names()
        .constraint(&["user_ids", "active"], check_people)
        .on_change(&["company_id"], keep_company)
        .permit(OWNER, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies())
        .done()?;
    b.model(RATE, "표준 단가")
        .field(
            "grade_id",
            many2one("직급", GRADE).required().on_delete_cascade(),
        )
        .field("date", date("이날부터").required().default(today()))
        .field(
            "amount",
            money("한 시간에", "currency_id")
                .required()
                .help("회사가 정한 표준입니다. 이 직급에 있는 누군가의 임금을 적지 마십시오."),
        )
        .field(
            "currency_id",
            related("통화", "grade_id.currency_id").stored(),
        )
        .field(
            "company_id",
            related("회사", "grade_id.company_id").stored(),
        )
        .order("grade_id, date desc, id desc")
        .unique(&["grade_id", "date"], "같은 날부터의 단가가 이미 있습니다.")
        .private_names()
        .constraint(&["amount"], check_amount)
        .permit(OWNER, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies())
        .done()?;
    b.secret_model(GRADE);
    b.secret_model(RATE);
    Ok(())
}

fn check_people(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !tx.flag(GRADE, *id, "active")? {
            continue;
        }
        let company = tx.link(GRADE, *id, "company_id")?;
        for user in tx.links(GRADE, *id, "user_ids")? {
            let others = field("user_ids")
                .any(field("id").eq(user))
                .and(field("id").ne(*id))
                .and(field("company_id").eq(company));
            if tx.count(GRADE, others)? > 0 {
                let name = tx.label("res.users", user)?;
                return Err(Error::Invalid(format!(
                    "{name}님은 이미 다른 직급에 있습니다. 거기서 먼저 빼십시오."
                )));
            }
        }
    }
    Ok(())
}

fn keep_company(_: &mut Tx, _: &[i64]) -> Res<()> {
    Err(refuse("직급의 회사는 바꿀 수 없습니다."))
}

fn check_amount(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        limit::check(tx, RATE, *id, &[("amount", "한 시간에")])?;
        if !tx.dec(RATE, *id, "amount")?.is_positive() {
            return Err(refuse("표준 단가는 0보다 커야 합니다."));
        }
    }
    Ok(())
}

/// The grade of a user in a company.
pub(super) fn of_user(tx: &mut Tx, user: i64, company: i64) -> Res<Option<i64>> {
    let own = field("user_ids")
        .any(field("id").eq(user))
        .and(field("company_id").eq(company));
    tx.sudo(|tx| tx.find(GRADE, own))
}

/// What an hour of the grade is worth on that day.
pub(super) fn rate_on(tx: &mut Tx, grade: i64, company: i64, date: Date) -> Res<Dec> {
    tx.sudo(|tx| {
        if tx.link(GRADE, grade, "company_id")? != Some(company) {
            return Err(refuse("프로젝트와 회사가 다른 직급입니다."));
        }
        let known = field("grade_id").eq(grade).and(field("date").le(date));
        let last = Query::new(known).order("date desc, id desc").page(0, 1);
        match tx.page(RATE, &last)?.first() {
            Some(rate) => tx.dec(RATE, *rate, "amount"),
            None => {
                let name = tx.text(GRADE, grade, "name")?;
                Err(Error::Invalid(format!(
                    "직급 '{name}'에는 {date}의 표준 단가가 없습니다. 수주 프로젝트 관리자에게 부탁하십시오."
                )))
            }
        }
    })
}
