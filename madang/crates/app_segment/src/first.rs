//! Which segment a line gets when nobody says one: by the category of its product, the department of the one in charge,
//! or its account. Each company has its own, since categories and accounts can be shared. Only the managers of the books
//! decide it, so a department that somebody moves in the directory of the company moves no money.

use crate::{find, refuse, segment};
use app_account::{MANAGER, READER, account};
use app_base::{company, product};
use app_hr::department;
use mbase::Res;
use mkernel::*;

pub const MODEL: &str = "segment.first";

/// What `by` may be, and the field that it goes with.
pub(crate) const BY: [(&str, &str, &str); 3] = [
    ("category", "상품 분류", "category_id"),
    ("department", "부서", "department_id"),
    ("account", "계정과목", "account_id"),
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let by: Vec<(&str, &str)> = BY.iter().map(|(key, label, _)| (*key, *label)).collect();
    b.model(MODEL, "처음 부문")
        .field(
            "by",
            choice("무엇으로", &by)
                .required()
                .default("category")
                .help("상품 분류, 부서, 계정과목의 차례로 보고 처음 있는 것을 씁니다."),
        )
        .field(
            "category_id",
            many2one("상품 분류", product::CATEGORY)
                .on_delete_cascade()
                .help("아래 분류에 따로 정하지 않으면 그 분류도 이것을 씁니다."),
        )
        .field(
            "department_id",
            many2one("부서", department::MODEL)
                .on_delete_cascade()
                .check_company()
                .help("아래 부서에 따로 정하지 않으면 그 부서도 이것을 씁니다."),
        )
        .field(
            "account_id",
            many2one("계정과목", account::MODEL)
                .on_delete_cascade()
                .check_company()
                .limit_to(field("type").is_in(find::RESULT))
                .help("상품도 부서도 말해 주지 않을 때만 씁니다. 임차료나 급여처럼 뜻이 하나인 계정에만 적으십시오."),
        )
        .field(
            "segment_id",
            many2one("부문", segment::MODEL)
                .required()
                .on_delete_restrict()
                .check_company()
                .limit_to(segment::usable()),
        )
        .field(
            "company_id",
            many2one("회사", company::MODEL)
                .required()
                .on_delete_cascade()
                .default(my_company()),
        )
        .field(
            "label",
            text("대상")
                .compute(
                    label,
                    &[
                        "by",
                        "category_id.full_name",
                        "department_id.full_name",
                        "account_id.label",
                    ],
                )
                .stored(),
        )
        .title("label")
        .order("by, label, id")
        .search_by(&["label"])
        .constraint(
            &[
                "by",
                "category_id",
                "department_id",
                "account_id",
                "company_id",
            ],
            check,
        )
        .logged()
        .permit(READER, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies())
        .done()
}

fn label(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let name = match tx.text(MODEL, *id, "by")?.as_str() {
            "department" => tx.text(MODEL, *id, "department_id.full_name")?,
            "account" => tx.text(MODEL, *id, "account_id.label")?,
            _ => tx.text(MODEL, *id, "category_id.full_name")?,
        };
        tx.assign(MODEL, *id, "label", name)?;
    }
    Ok(())
}

/// It says one thing, and no other one of the company says the same.
fn check(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let by = tx.text(MODEL, *id, "by")?;
        for (key, _, name) in BY {
            let own = tx.link(MODEL, *id, name)?;
            if (key == by) != own.is_some() {
                return Err(refuse(
                    "'무엇으로'에서 고른 것 하나만 적으십시오. 여럿이면 줄을 나누십시오.",
                ));
            }
            let company = tx.link(MODEL, *id, "company_id")?;
            let twins = field(name).eq(own).and(field("company_id").eq(company));
            if own.is_some() && tx.count(MODEL, twins)? > 1 {
                return Err(refuse("이 대상의 처음 부문은 이미 정했습니다."));
            }
        }
    }
    Ok(())
}
