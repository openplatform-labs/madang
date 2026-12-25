//! Money that comes in and goes out. Posting a payment posts an entry for it; what it settles is a matter of
//! `matching`.

mod figures;
pub(crate) mod pay;
pub(crate) mod post;
mod screens;

pub(crate) use screens::screens;

use crate::entry::{LINE, MODEL as MOVE};
use crate::{READER, USER, account, journal, matching, refuse, settings};
use app_base::{currency, limit, partner};
use mbase::{Dec, Error, Res};
use mkernel::*;

pub const MODEL: &str = "account.payment";

const DIRECTIONS: [(&str, &str); 2] = [("in", "수금"), ("out", "지급")];
const ROLES: [(&str, &str); 2] = [("customer", "고객"), ("vendor", "공급처")];
/// Its entry was taken back by another one.
const REVERSED: &str = "reversed";
const STATES: [(&str, &str); 4] = [
    ("draft", "초안"),
    ("posted", "완료"),
    (REVERSED, "되돌림"),
    ("cancelled", "취소"),
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let model = b.model(MODEL, "수금·지급");
    let model = head(model);
    let model = amounts(model);
    let is_posted = || field("state").eq("posted");
    model
        .title("label")
        .order("date desc, id desc")
        .search_by(&["name", "partner_id.label", "memo"])
        .logged()
        .constraint(
            &[
                "amount",
                "book_amount",
                "write_off",
                "write_off_account_id",
                "currency_id",
            ],
            check_amounts,
        )
        .constraint(
            &["journal_id.type", "journal_id.currency_id", "currency_id"],
            check_journal,
        )
        .constraint(
            &[
                "state",
                "direction",
                "role",
                "commercial_id",
                "journal_id",
                "currency_id",
                "amount",
                "book_amount",
                "write_off",
                "write_off_account_id",
                "date",
                "company_id",
                "move_id",
            ],
            post::check_posted,
        )
        .on_delete(before_delete)
        .action(
            Action::new("post", "전기", post::post)
                .visible_when(field("state").eq("draft"))
                .groups(&[USER])
                .sudo(),
        )
        .action(
            Action::new("settle", "오래된 것부터 맞추기", settle)
                .visible_when(is_posted().and(field("unmatched").ne(0)))
                .groups(&[USER])
                .sudo(),
        )
        .action(
            Action::new("unmatch", "맞춤 풀기", unmatch)
                .visible_when(is_posted().and(is_matched()))
                .groups(&[USER])
                .sudo(),
        )
        .action(
            Action::new("reset", "초안으로", post::reset)
                .visible_when(field("state").is_in(["posted", "cancelled"]))
                .groups(&[USER])
                .sudo(),
        )
        .action(
            Action::new("cancel", "취소", post::cancel)
                .visible_when(field("state").eq("draft"))
                .groups(&[USER])
                .sudo()
                .ask("이 수금·지급을 취소할까요?"),
        )
        .permit(READER, "r", Domain::All)
        .permit(USER, "crud", Domain::All)
        .restrict("crud", in_my_companies())
        .restrict("d", field("move_id").is_empty())
        .done()
}

fn head(model: ModelBuilder<'_>) -> ModelBuilder<'_> {
    model
        .field(
            "direction",
            choice("종류", &DIRECTIONS).required().default("in"),
        )
        .field(
            "role",
            choice("상대", &ROLES)
                .required()
                .compute(figures::usual_role, &["direction"])
                .stored()
                .editable()
                .help("고객이면 받을 돈, 공급처면 줄 돈에서 정리합니다."),
        )
        .field(
            "partner_id",
            many2one("거래처", partner::MODEL).required().tracked(),
        )
        .field(
            "commercial_id",
            many2one("대표 거래처", partner::MODEL)
                .on_delete_restrict()
                .compute(figures::commercial, &["partner_id.commercial_id", "state"])
                .stored(),
        )
        .field(
            "company_id",
            many2one("회사", "res.company")
                .required()
                .default(my_company()),
        )
        .field(
            "journal_id",
            many2one("은행·현금", journal::MODEL)
                .required()
                .check_company()
                .limit_to(
                    field("company_id")
                        .eq(this("company_id"))
                        .and(field("type").is_in(["bank", "cash"])),
                )
                .compute(figures::usual_journal, &["company_id"])
                .reads(&[journal::MODEL])
                .stored()
                .editable(),
        )
        .field(
            "date",
            date("날짜").required().default(today()).no_copy().tracked(),
        )
        .field(
            "memo",
            text("적요").help("전표의 내용이 됩니다. 송장 번호나 입금자 이름을 적습니다."),
        )
        .field(
            "document_ids",
            many2many("정리할 문서", MOVE)
                .limit_to(
                    field("commercial_id")
                        .eq(this("partner_id.commercial_id"))
                        .and(field("company_id").eq(this("company_id")))
                        .and(field("payment_state").is_in(["not_paid", "partial"])),
                )
                .no_copy()
                .help("전기하면 이 문서부터 맞춥니다. 비우면 미결로 남습니다."),
        )
        .field(
            "state",
            choice("상태", &STATES)
                .required()
                .default("draft")
                .readonly()
                .no_copy()
                .tracked(),
        )
        .field(
            "move_id",
            many2one("전표", MOVE)
                .readonly()
                .no_copy()
                .on_delete_restrict(),
        )
        .field("name", related("번호", "move_id.name").stored())
        .field(
            "label",
            text("수금·지급")
                .compute(figures::label, &["name", "direction", "partner_id.label"])
                .stored(),
        )
}

fn amounts(model: ModelBuilder<'_>) -> ModelBuilder<'_> {
    model
        .field(
            "currency_id",
            many2one("통화", currency::MODEL)
                .required()
                .compute(figures::usual_currency, &["journal_id", "company_id"])
                .reads(&["journal_id.currency_id", "company_id.currency_id"])
                .stored()
                .editable(),
        )
        .field(
            "book_currency_id",
            related("회사 통화", "company_id.currency_id").stored(),
        )
        .field(
            "is_foreign",
            boolean("외화")
                .compute(figures::is_foreign, &["currency_id", "book_currency_id"])
                .stored(),
        )
        .field("amount", money("금액", "currency_id").required().tracked())
        .field(
            "book_amount",
            money("장부 금액", "book_currency_id")
                .compute(figures::book_amount, &["amount", "currency_id", "date", "company_id"])
                .reads(currency::READS)
                .stored()
                .editable()
                .no_copy()
                .help("외화일 때 실제로 드나든 회사 통화의 금액입니다. 은행이 적용한 환율을 반영합니다."),
        )
        .field(
            "write_off",
            money("차액 정리", "currency_id").no_copy().help(
                "수수료처럼 돈은 오가지 않았지만 함께 정리할 금액입니다. 수수료를 더 냈으면 0보다 작게 적습니다.",
            ),
        )
        .field(
            "write_off_account_id",
            many2one("차액 계정", account::MODEL)
                .on_delete_restrict()
                .limit_to(
                    account::usable("company_id")
                        .and(field("group").is_in(["income", "expense"])),
                )
                .compute(figures::usual_write_off, &["company_id"])
                .reads(&[settings::MODEL])
                .stored()
                .editable(),
        )
        .field(
            "unmatched",
            money("맞추지 않은 금액", "currency_id")
                .compute(
                    figures::unmatched,
                    &["move_id.line_ids.kind", "move_id.line_ids.residual_currency"],
                )
                .stored(),
        )
}

fn check_amounts(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let amount = tx.dec(MODEL, *id, "amount")?;
        let booked = tx.dec(MODEL, *id, "book_amount")?;
        if !amount.is_positive() {
            return Err(refuse("'금액'은 0보다 커야 합니다."));
        }
        let typed = [
            ("amount", "금액"),
            ("book_amount", "장부 금액"),
            ("write_off", "차액 정리"),
        ];
        limit::check(tx, MODEL, *id, &typed)?;
        if booked.is_negative() {
            return Err(refuse("'장부 금액'은 0 이상이어야 합니다."));
        }
        if !tx.flag(MODEL, *id, "is_foreign")? && booked != amount {
            return Err(refuse("'장부 금액'은 회사 통화이면 금액과 같습니다."));
        }
        let write_off = tx.dec(MODEL, *id, "write_off")?;
        if !amount.add(write_off)?.is_positive() {
            return Err(refuse("'차액 정리'가 금액보다 큽니다."));
        }
        let has_account = tx.link(MODEL, *id, "write_off_account_id")?.is_some();
        if !write_off.is_zero() && !has_account {
            return Err(refuse("'차액 계정'을 정해 주십시오."));
        }
    }
    Ok(())
}

fn check_journal(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let kind = tx.text(MODEL, *id, "journal_id.type")?;
        if !matches!(kind.as_str(), "bank" | "cash") {
            return Err(refuse("'은행·현금'은 은행이나 현금 분개장이어야 합니다."));
        }
        let own = tx.link(MODEL, *id, "journal_id.currency_id")?;
        let books = tx.link(MODEL, *id, "book_currency_id")?;
        let is_own = own.is_none() || own == books;
        if !is_own && own != tx.link(MODEL, *id, "currency_id")? {
            return Err(refuse(
                "'통화'가 은행 계좌의 통화와 다릅니다. 다른 통화는 회사 통화 계좌로 적어 주십시오.",
            ));
        }
    }
    Ok(())
}

fn before_delete(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.link(MODEL, *id, "move_id")?.is_some() {
            let name = tx.text(MODEL, *id, "name")?;
            return Err(Error::Invalid(format!(
                "번호가 붙은 수금·지급({name})은 지울 수 없습니다. 취소해 주십시오."
            )));
        }
    }
    Ok(())
}

/// Matches what is open with everything that the partner still has open.
/// Its entry is used for a document or for another payment.
fn is_matched() -> Domain {
    field("move_id.debit_match_ids")
        .is_set()
        .or(field("move_id.credit_match_ids").is_set())
}

fn entries(tx: &mut Tx, ids: &[i64]) -> Res<Vec<i64>> {
    let mut entries = Vec::new();
    for id in ids {
        entries.extend(tx.link(MODEL, *id, "move_id")?);
    }
    Ok(entries)
}

fn start_unmatch(tx: &mut Tx, ids: &[i64], known: &Vals) -> Res<Vals> {
    let entries = entries(tx, ids)?;
    matching::dialog::start_undo(tx, &entries, known)
}

fn unmatch(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let entries = entries(tx, ids)?;
    matching::dialog::undo(tx, &entries, args)
}

fn settle(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let mut count = 0usize;
    for id in ids {
        let own = field("move_id")
            .eq(tx.link(MODEL, *id, "move_id")?)
            .and(field("is_open").eq(true));
        let mut lines = tx.search(LINE, own)?;
        for line in lines.clone() {
            let is_credit = tx.dec(LINE, line, "residual_currency")?.is_negative();
            let other = if is_credit {
                field("residual_currency").gt(0)
            } else {
                field("residual_currency").lt(0)
            };
            let fitting = field("is_open")
                .eq(true)
                .and(field("company_id").eq(tx.link(LINE, line, "company_id")?))
                .and(field("account_id").eq(tx.link(LINE, line, "account_id")?))
                .and(field("partner_id").eq(tx.link(LINE, line, "partner_id")?))
                .and(field("currency_id").eq(tx.link(LINE, line, "currency_id")?))
                .and(other);
            lines.extend(tx.search(LINE, fitting)?);
        }
        count = count.saturating_add(matching::settle(tx, &lines)?.len());
    }
    Ok(Outcome::Notice(match count {
        0 => "맞출 미결 문서가 없습니다.".to_string(),
        _ => format!("{count}건을 맞추었습니다."),
    }))
}
