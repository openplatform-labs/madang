//! Whether a company keeps evidence, since when, who hears if something is wrong, and when it was last looked at.

use super::{Kind, check, note, rules};
use crate::refuse;
use app_account::entry;
use app_base::company;
use app_crm::{MANAGER, sellers};
use app_sale::order;
use mbase::{Error, Res};
use mkernel::*;

pub const MODEL: &str = "commerce.watch";
const BEFORE: &str = "증거를 남기기 전에 확정한 문서";

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "증거 남기기")
        .field(
            "company_id",
            many2one("회사", company::MODEL)
                .required()
                .on_delete_restrict()
                .default(my_company()),
        )
        .field(
            "person_id",
            many2one("알릴 사람", "res.users")
                .tracked()
                .on_delete_restrict()
                .limit_to(sellers().and(field("group_ids.code").eq(MANAGER)))
                .help("문서와 증거가 맞지 않으면 이 사람에게 할 일이 생깁니다. 영업 관리자여야 합니다."),
        )
        .field("since", datetime("시작한 때").readonly().no_copy().tracked())
        .field("checked", datetime("마지막으로 견준 때").readonly().no_copy())
        .field("result", text("견준 결과").readonly().no_copy())
        .field(
            "compared",
            datetime("따로 둔 머리와 맞은 때")
                .readonly()
                .no_copy()
                .help("증거 프로그램이 갖고 있는 해시와 여기의 해시가 같았던 마지막 때입니다."),
        )
        .field("compared_no", integer("그때의 증거 번호").readonly().no_copy())
        .field("name", related("회사 이름", "company_id.name").stored())
        .title("name")
        .unique(&["company_id"], "이 회사의 것이 이미 있습니다.")
        .constraint(&["person_id"], check_person)
        .on_change(&["company_id"], keep_company)
        .on_delete(keep)
        .logged()
        .action(
            Action::new("start", "시작하기", start)
                .groups(&[MANAGER])
                .visible_when(field("since").is_empty())
                .ask("지금부터 확정하는 주문과 청구서마다 증거를 남깁니다. 이미 확정한 것도 지금의 내용으로 한 번 남깁니다. 시작한 뒤에는 멈출 수 없습니다. 시작할까요?"),
        )
        .action(
            Action::new("check", "모두 견주기", check_all)
                .groups(&[MANAGER])
                .visible_when(field("since").is_set()),
        )
        .permit(MANAGER, "cru", Domain::All)
        .restrict("cru", in_my_companies())
        .done()
}

fn check_person(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if let Some(person) = tx.link(MODEL, *id, "person_id")? {
            let fits = sellers()
                .and(field("id").eq(person))
                .and(field("group_ids.code").eq(MANAGER));
            if tx.count("res.users", fits)? == 0 {
                return Err(refuse("'알릴 사람'은 영업 관리자여야 합니다."));
            }
        }
    }
    Ok(())
}

fn keep_company(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.datetime(MODEL, *id, "since")?.is_some() {
            return Err(refuse("증거를 남기기 시작한 회사는 바꿀 수 없습니다."));
        }
    }
    Ok(())
}

fn keep(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.datetime(MODEL, *id, "since")?.is_some() {
            return Err(refuse("증거를 남기기 시작한 뒤에는 지울 수 없습니다."));
        }
    }
    Ok(())
}

pub(crate) fn of(tx: &mut Tx, company: i64) -> Res<Option<i64>> {
    let started = field("company_id").eq(company).and(field("since").is_set());
    tx.find(MODEL, started)
}

pub(crate) fn is_on(tx: &mut Tx, company: i64) -> Res<bool> {
    Ok(of(tx, company)?.is_some())
}

/// What was confirmed before gets its evidence now, so that from here on everything that counts has one.
fn start(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let [id] = ids else {
        return Err(refuse("회사 하나를 고르십시오."));
    };
    let company = tx
        .link(MODEL, *id, "company_id")?
        .ok_or_else(|| Error::Bug("a watch without a company".to_string()))?;
    let now = tx.now();
    let count = tx.sudo(|tx| {
        tx.set(MODEL, *id, "since", now)?;
        let mut count = 0_usize;
        for (kind, ids) in counting(tx, company)? {
            for id in ids {
                note(tx, kind, id, BEFORE)?;
                count = count.saturating_add(1);
            }
        }
        Ok(count)
    })?;
    Ok(Outcome::Notice(format!(
        "시작했습니다. 이미 확정한 문서 {count}건의 증거를 남겼습니다."
    )))
}

/// Every document of a company that has to have evidence, the oldest first.
pub(super) fn counting(tx: &mut Tx, company: i64) -> Res<[(Kind, Vec<i64>); 2]> {
    let of = |state: &str| {
        field("company_id")
            .eq(company)
            .and(field("state").eq(state))
    };
    let orders = Query::new(of("confirmed")).order("id").archived();
    let orders = tx.page(order::MODEL, &orders)?;
    let invoices = of("posted").and(field("kind").is_in(rules::INVOICES));
    let invoices = tx.page(entry::MODEL, &Query::new(invoices).order("id").archived())?;
    Ok([(Kind::Order, orders), (Kind::Invoice, invoices)])
}

fn check_all(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let mut results = Vec::new();
    for id in ids {
        let company = tx.link(MODEL, *id, "company_id")?;
        if let Some(company) = company {
            results.push(tx.sudo(|tx| check::company(tx, company))?.told());
        }
    }
    Ok(Outcome::Notice(results.join("\n")))
}
