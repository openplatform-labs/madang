//! Which debit was settled by which credit. What is open of an invoice, a payment or a refund follows from these records
//! alone.

pub(crate) mod dialog;
mod exchange;
mod pair;
mod screens;

pub(crate) use pair::release;
pub use pair::{pair, settle, undo};
pub(crate) use screens::{screens, undo_dialog};

use crate::entry::{LINE, MODEL as MOVE};
use crate::{READER, USER, refuse};
use mbase::{Error, Res};
use mkernel::*;

pub const MODEL: &str = "account.match";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "맞춤")
        .field(
            "debit_line_id",
            many2one("차변", LINE)
                .required()
                .readonly()
                .on_delete_restrict(),
        )
        .field(
            "credit_line_id",
            many2one("대변", LINE)
                .required()
                .readonly()
                .on_delete_restrict(),
        )
        .field("debit_move_id", many2one("차변 전표", MOVE).stored())
        .field("credit_move_id", many2one("대변 전표", MOVE).stored())
        .compute(
            &["debit_move_id", "credit_move_id"],
            entries,
            &["debit_line_id.move_id", "credit_line_id.move_id"],
        )
        .field(
            "amount",
            money("장부 금액", "company_currency_id").readonly(),
        )
        .field(
            "amount_currency",
            money("맞춘 금액", "currency_id")
                .readonly()
                .help("문서의 통화로 적습니다."),
        )
        .field(
            "currency_id",
            related("통화", "debit_line_id.currency_id").stored(),
        )
        .field(
            "company_currency_id",
            related("회사 통화", "debit_line_id.company_currency_id").stored(),
        )
        .field(
            "date",
            date("맞춘 날")
                .required()
                .readonly()
                .indexed()
                .help("두 전표 가운데 늦은 날입니다."),
        )
        .field(
            "exchange_move_id",
            many2one("환차 전표", MOVE).readonly().on_delete_restrict(),
        )
        .field("is_exchange", boolean("환차 정리").readonly())
        .field(
            "account_id",
            related("계정과목", "debit_line_id.account_id").stored(),
        )
        .field(
            "partner_id",
            related("거래처", "debit_line_id.partner_id").stored(),
        )
        .field(
            "company_id",
            related("회사", "debit_line_id.company_id").stored(),
        )
        .field(
            "label",
            text("맞춤").compute(label, &["debit_line_id", "credit_line_id"]),
        )
        .title("label")
        .search_by(&[
            "debit_move_id.name",
            "credit_move_id.name",
            "partner_id.name",
        ])
        .order("date desc, id desc")
        .constraint(
            &[
                "amount",
                "amount_currency",
                "debit_line_id.residual",
                "debit_line_id.residual_currency",
                "credit_line_id.residual",
                "credit_line_id.residual_currency",
            ],
            check,
        )
        .action(
            Action::new("undo", "맞춤 풀기", undo_action)
                .visible_when(field("is_exchange").eq(false))
                .groups(&[USER])
                .read_only()
                .sudo()
                .ask("맞춤을 풀까요? 두 금액이 다시 미결로 남습니다."),
        )
        .permit(READER, "r", Domain::All)
        .restrict("crud", in_my_companies())
        .done()
}

fn entries(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        for (name, path) in [
            ("debit_move_id", "debit_line_id.move_id"),
            ("credit_move_id", "credit_line_id.move_id"),
        ] {
            let entry = tx.link(MODEL, *id, path)?;
            tx.assign(MODEL, *id, name, entry)?;
        }
    }
    Ok(())
}

fn label(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut names = Vec::new();
        for side in ["debit_move_id", "credit_move_id"] {
            names.push(tx.sudo(|tx| tx.link_label(MODEL, *id, side))?);
        }
        tx.assign(MODEL, *id, "label", names.join(" ↔ "))?;
    }
    Ok(())
}

/// Nothing is settled twice: neither side goes past zero.
fn check(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        for name in ["amount", "amount_currency"] {
            if tx.dec(MODEL, *id, name)?.is_negative() {
                return Err(Error::Bug("a match below zero".to_string()));
            }
        }
        for (side, is_debit) in [("debit_line_id", true), ("credit_line_id", false)] {
            for name in ["residual", "residual_currency"] {
                let rest = tx.dec(MODEL, *id, &format!("{side}.{name}"))?;
                let is_past = if is_debit {
                    rest.is_negative()
                } else {
                    rest.is_positive()
                };
                if is_past {
                    return Err(refuse("맞춘 금액이 남은 금액보다 큽니다."));
                }
            }
        }
    }
    Ok(())
}

fn undo_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    undo(tx, ids)?;
    Ok(Outcome::Notice("맞춤을 풀었습니다.".to_string()))
}
