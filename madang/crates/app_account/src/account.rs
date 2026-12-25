//! The chart of accounts. An account without a company belongs to all of them, as the categories of products do that
//! point to accounts.

mod screens;

pub(crate) use screens::screens;

use crate::{MANAGER, READER, entry, matching, refuse};
use app_base::currency;
use mbase::{Error, Res};
use mkernel::*;

pub const MODEL: &str = "account.account";

pub const RECEIVABLE: &str = "receivable";
pub const PAYABLE: &str = "payable";
pub const CASH: &str = "cash";

/// Key, label, group. Reports show them in this order.
pub(crate) const TYPES: [(&str, &str, &str); 17] = [
    (CASH, "현금과 예금", "asset"),
    (RECEIVABLE, "매출채권", "asset"),
    ("inventory", "재고자산", "asset"),
    ("current_asset", "기타 유동자산", "asset"),
    ("fixed_asset", "유형자산", "asset"),
    ("other_asset", "기타 비유동자산", "asset"),
    (PAYABLE, "매입채무", "liability"),
    ("current_liability", "기타 유동부채", "liability"),
    ("long_liability", "비유동부채", "liability"),
    ("equity", "자본", "equity"),
    ("retained", "이익잉여금", "equity"),
    ("revenue", "매출", "income"),
    ("other_income", "영업외수익", "income"),
    ("cost_of_sales", "매출원가", "expense"),
    ("expense", "판매비와관리비", "expense"),
    ("other_expense", "영업외비용", "expense"),
    ("income_tax", "법인세비용", "expense"),
];

const GROUPS: [(&str, &str); 5] = [
    ("asset", "자산"),
    ("liability", "부채"),
    ("equity", "자본"),
    ("income", "수익"),
    ("expense", "비용"),
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let types: Vec<(&str, &str)> = TYPES.iter().map(|(key, label, _)| (*key, *label)).collect();
    b.model(MODEL, "계정과목")
        .field(
            "code",
            text("코드")
                .required()
                .indexed()
                .no_copy()
                .help("숫자와 영문자를 씁니다. 보고서의 순서가 됩니다."),
        )
        .field("name", text("계정 이름").required())
        .field(
            "label",
            text("계정과목").compute(label, &["code", "name"]).stored(),
        )
        .field(
            "type",
            choice("유형", &types)
                .required()
                .help("보고서에서 놓이는 자리와 쓰임을 정합니다."),
        )
        .field(
            "group",
            choice("구분", &GROUPS).compute(group, &["type"]).stored(),
        )
        .field(
            "can_match",
            boolean("맞춤 사용")
                .compute(can_match, &["type"])
                .stored()
                .editable()
                .help(
                    "차변과 대변을 맞추어 남은 금액을 셉니다. 매출채권과 매입채무는 언제나 셉니다.",
                ),
        )
        .field(
            "currency_id",
            many2one("통화", currency::MODEL)
                .on_delete_restrict()
                .help("정하면 이 통화로만 적습니다. 외화 예금에 씁니다."),
        )
        .field(
            "company_id",
            many2one("회사", "res.company").help("비워 두면 모든 회사가 함께 씁니다."),
        )
        .field("note", multiline("설명"))
        .field("active", boolean("사용").default(true))
        .title("label")
        .order("code, id")
        .search_by(&["code", "name"])
        .unique(
            &["code", "company_id"],
            "'코드'가 같은 계정과목이 이미 있습니다. 보관한 계정과목도 확인해 주십시오.",
        )
        .constraint(&["code", "company_id"], check_code)
        .constraint(&["type", "can_match"], check_match)
        .on_change(&["type", "currency_id"], keep_used)
        .on_change(&["can_match"], keep_matched)
        .on_change(&["company_id"], keep_company)
        .action(
            Action::new("show_lines", "거래 내역", show_lines)
                .read_only()
                .groups(&[READER]),
        )
        .permit(READER, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies_or_shared())
        .done()
}

/// The accounts of these types that the company can use, by their codes.
pub fn of_types(tx: &mut Tx, company: i64, types: &[&str]) -> Res<Vec<i64>> {
    let shared = field("company_id").is_empty();
    let own = field("company_id").eq(company);
    let wanted = field("type").is_in(owned(types)).and(own.or(shared));
    tx.sudo(|tx| tx.page(MODEL, &Query::new(wanted).archived()))
}

/// For `Field::limit_to` of an account: those that the company at `path` can use.
pub fn usable(path: &str) -> Domain {
    field("company_id")
        .is_empty()
        .or(field("company_id").eq(this(path)))
}

/// Refuses an archived account for something new.
pub(crate) fn check_used(tx: &mut Tx, id: i64) -> Res<()> {
    if tx.flag(MODEL, id, "active")? {
        return Ok(());
    }
    let label = tx.text(MODEL, id, "label")?;
    Err(Error::Invalid(format!(
        "보관한 계정과목입니다: {label}. 다른 계정과목을 고르거나 계정과목 목록에서 되살려 주십시오."
    )))
}

/// Keys of a choice as a condition takes them.
pub(crate) fn owned(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|key| key.to_string()).collect()
}

fn label(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let (code, name) = (tx.text(MODEL, *id, "code")?, tx.text(MODEL, *id, "name")?);
        tx.assign(MODEL, *id, "label", format!("{code} {name}"))?;
    }
    Ok(())
}

fn group(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let kind = tx.text(MODEL, *id, "type")?;
        let found = TYPES.iter().find(|(key, _, _)| *key == kind);
        let group = found.map_or("", |(_, _, group)| *group);
        tx.assign(MODEL, *id, "group", group)?;
    }
    Ok(())
}

/// `None` where the user decides.
fn must_match(kind: &str) -> Option<bool> {
    match kind {
        RECEIVABLE | PAYABLE => Some(true),
        "current_asset" | "other_asset" | "current_liability" | "long_liability" => None,
        _ => Some(false),
    }
}

fn can_match(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if let Some(can_match) = must_match(&tx.text(MODEL, *id, "type")?) {
            tx.assign(MODEL, *id, "can_match", can_match)?;
        }
    }
    Ok(())
}

fn check_code(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let code = tx.text(MODEL, *id, "code")?;
        let is_fine = |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, '-' | '.');
        if code.is_empty() || !code.chars().all(is_fine) {
            return Err(refuse(
                "'코드'에는 숫자, 영문자, 점, 붙임표만 쓸 수 있습니다.",
            ));
        }
        // A company sees the shared accounts next to its own.
        let mut same = field("code").eq(code).and(field("id").ne(*id));
        if let Some(company) = tx.link(MODEL, *id, "company_id")? {
            let near = field("company_id").eq(company);
            same = same.and(near.or(field("company_id").is_empty()));
        }
        if !tx.page(MODEL, &Query::new(same).archived())?.is_empty() {
            return Err(refuse(
                "'코드'가 같은 계정과목이 이미 있습니다. 보관한 계정과목도 확인해 주십시오.",
            ));
        }
    }
    Ok(())
}

fn check_match(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let must = must_match(&tx.text(MODEL, *id, "type")?);
        if let Some(must) = must
            && must != tx.flag(MODEL, *id, "can_match")?
        {
            return Err(refuse(if must {
                "'맞춤 사용'은 매출채권과 매입채무에서 끌 수 없습니다."
            } else {
                "'맞춤 사용'은 이 유형의 계정과목에서 켤 수 없습니다."
            }));
        }
    }
    Ok(())
}

fn keep_used(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let used = field("account_id").is_in(ids.to_vec());
    if tx.count(entry::LINE, used.and(field("state").eq("posted")))? > 0 {
        return Err(refuse(
            "전기된 전표가 있는 계정과목의 유형과 통화는 바꿀 수 없습니다. 새 계정과목을 만들어 주십시오.",
        ));
    }
    Ok(())
}

fn keep_matched(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let matched = field("account_id").eq(*id);
        if !tx.flag(MODEL, *id, "can_match")? && tx.count(matching::MODEL, matched)? > 0 {
            return Err(refuse(
                "이미 맞춘 금액이 있는 계정과목에서는 '맞춤 사용'을 끌 수 없습니다.",
            ));
        }
    }
    Ok(())
}

fn keep_company(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let Some(company) = tx.link(MODEL, *id, "company_id")? else {
            continue;
        };
        let foreign = field("account_id")
            .eq(*id)
            .and(field("company_id").ne(company));
        if tx.count(entry::LINE, foreign)? > 0 {
            return Err(refuse("다른 회사의 전표에서 쓰인 계정과목입니다."));
        }
    }
    Ok(())
}

fn show_lines(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let posted = field("state")
        .eq("posted")
        .and(field("account_id").is_in(ids.to_vec()));
    let title = match ids {
        [id] => tx.label(MODEL, *id)?,
        _ => "거래 내역".to_string(),
    };
    Ok(Outcome::OpenList {
        model: entry::LINE.to_string(),
        domain: posted,
        title,
    })
}
