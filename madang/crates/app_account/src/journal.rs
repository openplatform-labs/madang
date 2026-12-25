//! Journals: each has its own series of numbers.

pub(crate) mod number;
mod screens;

pub(crate) use screens::screens;

use crate::{MANAGER, READER, account, refuse};
use app_base::currency;
use mbase::{Error, Res};
use mkernel::*;

pub const MODEL: &str = "account.journal";
/// How far the numbers of a journal have come, for each year or month.
pub(crate) const COUNTS: &str = "account.journal.count";

const TYPES: [(&str, &str); 5] = [
    ("sale", "매출"),
    ("purchase", "매입"),
    ("bank", "은행"),
    ("cash", "현금"),
    ("general", "일반"),
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "분개장")
        .field("name", text("이름").required())
        .field(
            "type",
            choice("종류", &TYPES).required().default("general"),
        )
        .field(
            "code",
            text("번호 머리말")
                .required()
                .no_copy()
                .help("전표 번호의 앞부분입니다. 번호가 하나라도 붙은 뒤에는 바꿀 수 없습니다."),
        )
        .field(
            "refund_code",
            text("환불 머리말")
                .no_copy()
                .help("환불 전표에 따로 붙는 앞부분입니다. 비우면 같은 번호를 씁니다."),
        )
        .field(
            "restart",
            choice("번호 다시 시작", &[("year", "해마다"), ("month", "달마다")])
                .required()
                .default("year"),
        )
        .field(
            "account_id",
            many2one("기본 계정", account::MODEL)
                .on_delete_restrict()
                .limit_to(account::usable("company_id"))
                .help("은행과 현금은 돈이 드나드는 계정, 매출과 매입은 상품에 계정이 없을 때 쓸 계정입니다."),
        )
        .field(
            "currency_id",
            many2one("통화", currency::MODEL)
                .on_delete_restrict()
                .help("비워 두면 회사의 통화입니다."),
        )
        .field(
            "company_id",
            many2one("회사", "res.company")
                .required()
                .default(my_company()),
        )
        .field("sequence", integer("순서").default(10))
        .field("active", boolean("사용").default(true))
        .order("sequence, id")
        .search_by(&["name", "code"])
        .constraint(&["code", "refund_code", "company_id"], check_codes)
        .constraint(
            &[
                "type",
                "account_id",
                "account_id.type",
                "account_id.currency_id",
                "currency_id",
            ],
            check_account,
        )
        .on_change(
            &["code", "refund_code", "restart", "type", "company_id"],
            keep_used,
        )
        .permit(READER, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies())
        .done()?;
    number::register(b)
}

/// The first journal of this type in the company, in the order that the user gave them.
pub fn first(tx: &mut Tx, company: i64, kind: &str) -> Res<Option<i64>> {
    let wanted = field("company_id").eq(company).and(field("type").eq(kind));
    tx.sudo(|tx| tx.find(MODEL, wanted))
}

fn check_codes(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let code = tx.text(MODEL, *id, "code")?;
        let refund = tx.text(MODEL, *id, "refund_code")?;
        let is_fine = |letter: char| letter.is_alphanumeric() || letter == '-';
        for (label, text) in [("번호 머리말", &code), ("환불 머리말", &refund)] {
            if !text.chars().all(is_fine) {
                return Err(Error::Invalid(format!(
                    "'{label}'에는 글자, 숫자, 붙임표만 쓸 수 있습니다."
                )));
            }
        }
        if code == refund {
            return Err(refuse("'환불 머리말'은 번호 머리말과 달라야 합니다."));
        }
        let company = tx.link(MODEL, *id, "company_id")?;
        let others = field("company_id").eq(company).and(field("id").ne(*id));
        for other in tx.page(MODEL, &Query::new(others).archived())? {
            for path in ["code", "refund_code"] {
                let taken = tx.text(MODEL, other, path)?;
                if !taken.is_empty() && (taken == code || taken == refund) {
                    let name = tx.text(MODEL, other, "name")?;
                    return Err(Error::Invalid(format!(
                        "머리말 '{taken}'은(는) 분개장 '{name}'이(가) 쓰고 있습니다."
                    )));
                }
            }
        }
    }
    Ok(())
}

fn check_account(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let kind = tx.text(MODEL, *id, "type")?;
        let has_money = matches!(kind.as_str(), "bank" | "cash");
        let Some(account) = tx.link(MODEL, *id, "account_id")? else {
            if has_money {
                return Err(refuse("'기본 계정'에 돈이 드나드는 계정을 정해 주십시오."));
            }
            continue;
        };
        let is_cash = tx.text(account::MODEL, account, "type")? == account::CASH;
        if has_money != is_cash {
            return Err(refuse(if has_money {
                "'기본 계정'은 유형이 현금과 예금인 계정이어야 합니다."
            } else {
                "'기본 계정'으로 현금과 예금 계정을 쓸 수 없습니다."
            }));
        }
        let own = tx.link(account::MODEL, account, "currency_id")?;
        if has_money && own.is_some() && own != tx.link(MODEL, *id, "currency_id")? {
            return Err(refuse("'통화'가 기본 계정의 통화와 다릅니다."));
        }
    }
    Ok(())
}

fn keep_used(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let counts = field("journal_id").is_in(ids.to_vec());
    if tx.count(COUNTS, counts)? > 0 {
        return Err(refuse(
            "번호가 붙은 전표가 있는 분개장의 머리말, 종류, 번호 방식은 바꿀 수 없습니다. 새 분개장을 만들어 주십시오.",
        ));
    }
    Ok(())
}
