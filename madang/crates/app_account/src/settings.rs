//! What a company has decided about its books, one record for each company. Only the managers of the books change it,
//! who needn't be managers of the system.

mod lock;
mod screens;

pub use lock::{check_open, earliest, fiscal_start, open_day};
pub(crate) use screens::screens;

use crate::{MANAGER, READER, account, entry, journal, refuse, seed, tax};
use app_base::company;
use mbase::{Error, Res};
use mcalc::tax::Rounding;
use mkernel::*;

pub const MODEL: &str = "account.settings";

/// For `Field::reads` of a computation that uses the settings.
pub const READS: &[&str] = &[MODEL];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let account = |label: &str, types: &[&str]| {
        many2one(label, account::MODEL)
            .on_delete_restrict()
            .limit_to(account::usable("company_id").and(field("type").is_in(account::owned(types))))
    };
    let general = |label: &str| {
        many2one(label, journal::MODEL)
            .on_delete_restrict()
            .check_company()
            .limit_to(
                field("company_id")
                    .eq(this("company_id"))
                    .and(field("type").eq("general")),
            )
    };
    let roundings = [("document", "문서 합계에서 한 번"), ("line", "품목마다")];
    b.model(MODEL, "회계 설정")
        .field(
            "company_id",
            many2one("회사", company::MODEL)
                .required()
                .readonly()
                .on_delete_cascade(),
        )
        .field("name", related("회사", "company_id.name").stored())
        .field(
            "lock_date",
            date("마감일").tracked().help(
                "이 날짜까지는 전기하거나 되돌릴 수 없습니다. 필요하면 다시 앞당기거나 비울 수 있습니다.",
            ),
        )
        .field(
            "hard_lock_date",
            date("확정 마감일").tracked().help(
                "이 날짜까지는 영구히 닫힙니다. 한 번 정하면 앞당기거나 비울 수 없습니다.",
            ),
        )
        .field(
            "closed_through",
            date("닫힌 날짜").readonly().groups(&[]),
        )
        .field(
            "fiscal_month",
            integer("회계연도 시작 월")
                .default(1)
                .tracked()
                .help("1이면 1월 1일부터 12월 31일까지입니다."),
        )
        .field(
            "tax_rounding",
            choice("세액 반올림", &roundings)
                .required()
                .default("document")
                .tracked(),
        )
        .field(
            "receivable_id",
            account("받을 돈 계정", &[account::RECEIVABLE]),
        )
        .field("payable_id", account("줄 돈 계정", &[account::PAYABLE]))
        .field(
            "revenue_id",
            account("매출 계정", &["revenue", "other_income"]),
        )
        .field(
            "expense_id",
            account("비용 계정", &["expense", "cost_of_sales", "other_expense"]),
        )
        .field(
            "gain_id",
            account("환차익 계정", &["other_income", "revenue"]),
        )
        .field(
            "loss_id",
            account("환차손 계정", &["other_expense", "expense"]),
        )
        .field(
            "fee_id",
            account(
                "수수료 계정",
                &["expense", "other_expense", "other_income"],
            )
            .help("수금하거나 지급할 때 생긴 차액을 정리하는 기본 계정입니다."),
        )
        .field("general_journal_id", general("일반 분개장"))
        .field("exchange_journal_id", general("환차 분개장"))
        .field(
            "sale_tax_ids",
            many2many("매출 세금", tax::MODEL)
                .limit_to(tax::usable("sale", "company_id"))
                .help("상품에 세금이 없을 때 씁니다."),
        )
        .field(
            "purchase_tax_ids",
            many2many("매입 세금", tax::MODEL)
                .limit_to(tax::usable("purchase", "company_id"))
                .help("상품에 세금이 없을 때 씁니다."),
        )
        .field(
            "sale_tax_abroad_ids",
            many2many("해외 매출 세금", tax::MODEL)
                .limit_to(tax::usable("sale", "company_id"))
                .help("다른 나라의 거래처에 팔 때 상품의 세금 대신 씁니다. 비우면 세금이 없습니다."),
        )
        .field(
            "purchase_tax_abroad_ids",
            many2many("해외 매입 세금", tax::MODEL)
                .limit_to(tax::usable("purchase", "company_id"))
                .help(
                    "다른 나라의 거래처에서 살 때 상품의 세금 대신 씁니다. 수입 부가세는 세관에 따로 내므로 보통 비워 둡니다.",
                ),
        )
        .title("name")
        .order("name, id")
        .unique(&["company_id"], "회사마다 회계 설정은 하나입니다.")
        .constraint(&["fiscal_month"], check_month)
        .on_change(&["hard_lock_date"], lock::close)
        .on_create(lock::close)
        .on_delete(keep)
        .logged()
        .permit(READER, "r", Domain::All)
        .permit(MANAGER, "ru", Domain::All)
        .restrict("crud", in_my_companies())
        .done()?;
    b.extend(company::MODEL)
        .field(
            "account_settings_ids",
            one2many("회계 설정", MODEL, "company_id"),
        )
        .on_create(prepare)
        .on_change(&["currency_id"], keep_currency)
        .done()
}

/// The settings of the company.
pub fn of(tx: &mut Tx, company: i64) -> Res<i64> {
    let found = tx.sudo(|tx| tx.find(MODEL, field("company_id").eq(company)))?;
    found.ok_or_else(|| refuse("이 회사의 회계 설정이 없습니다. 회계 관리자에게 알려 주십시오."))
}

/// An account or a journal of the settings. If it isn't there, the message names it.
pub fn link(tx: &mut Tx, company: i64, name: &str) -> Res<i64> {
    let settings = of(tx, company)?;
    if let Some(found) = tx.sudo(|tx| tx.link(MODEL, settings, name))? {
        return Ok(found);
    }
    let label = tx.registry().field(MODEL, name)?.label.clone();
    Err(Error::Invalid(format!(
        "회계 설정에서 '{label}'을(를) 정해 주십시오."
    )))
}

pub fn rounding(tx: &mut Tx, company: i64) -> Res<Rounding> {
    let settings = of(tx, company)?;
    let rounding = tx.sudo(|tx| tx.text(MODEL, settings, "tax_rounding"))?;
    Ok(match rounding.as_str() {
        "line" => Rounding::PerLine,
        _ => Rounding::PerDocument,
    })
}

fn check_month(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !(1..=12).contains(&tx.int(MODEL, *id, "fiscal_month")?) {
            return Err(refuse("'회계연도 시작 월'은 1부터 12까지입니다."));
        }
    }
    Ok(())
}

fn keep(_: &mut Tx, _: &[i64]) -> Res<()> {
    Err(refuse("회계 설정은 지울 수 없습니다."))
}

/// A company that comes later gets its journals and accounts at once. The first one is there before the chart is, so
/// the seed takes care of it.
fn prepare(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    if tx.count(account::MODEL, Domain::All)? == 0 {
        return Ok(());
    }
    for id in ids {
        seed::company(tx, *id)?;
    }
    Ok(())
}

fn keep_currency(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let entries = field("company_id").is_in(ids.to_vec());
    if tx.count(entry::MODEL, entries)? > 0 {
        return Err(refuse("전표가 있는 회사의 '통화'는 바꿀 수 없습니다."));
    }
    Ok(())
}
