//! From which place and lot to which place the goods of a line go: what is set aside for it while it is open, and what
//! went when it is done. The sum of `reserved` explains the reservations of `stock.quant`, the sum of `done` the goods.

use crate::{USER, location, lot, moves, transfer};
use app_base::{limit, product};
use mbase::Res;
use mkernel::*;

pub const MODEL: &str = "stock.move.line";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "입출고 내역")
        .field(
            "move_id",
            many2one("입출고 품목", moves::MODEL)
                .required()
                .on_delete_cascade(),
        )
        .field("product_id", many2one("상품", product::MODEL).required())
        .field(
            "lot_id",
            many2one("로트·일련번호", lot::MODEL).on_delete_restrict(),
        )
        .field(
            "source_id",
            many2one("출발 위치", location::MODEL).required(),
        )
        .field(
            "target_id",
            many2one("도착 위치", location::MODEL).required(),
        )
        .field(
            "place",
            text("위치").compute(place, &["source_id", "target_id"]),
        )
        .field("reserved", decimal("예약"))
        .field("done", decimal("수량"))
        .field("date", date("완료일").indexed())
        .field("unit_id", related("단위", "product_id.unit_id"))
        .field(
            "transfer_id",
            many2one("입출고", transfer::MODEL)
                .compute(transfer, &["move_id.transfer_id"])
                .stored(),
        )
        .field("kind", related("종류", "move_id.kind").stored())
        .field(
            "partner_id",
            related("거래처", "move_id.partner_id").stored(),
        )
        .field("company_id", related("회사", "move_id.company_id").stored())
        .field("label", related("이름", "product_id.label").stored())
        .title("label")
        .order("date desc, id desc")
        .search_by(&[
            "product_id.label",
            "product_id.barcode",
            "lot_id.name",
            "transfer_id.name",
        ])
        .constraint(&["done"], check_size)
        .permit(USER, "r", Domain::All)
        .restrict("r", in_my_companies())
        .done()?;
    b.extend(transfer::MODEL)
        .field("line_ids", one2many("내역", MODEL, "transfer_id"))
        .done()
}

fn check_size(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.link(MODEL, *id, "move_id.return_of_id")?.is_none() {
            limit::check(tx, MODEL, *id, &[("done", "수량")])?;
        }
    }
    Ok(())
}

fn transfer(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let transfer = tx.link(MODEL, *id, "move_id.transfer_id")?;
        tx.assign(MODEL, *id, "transfer_id", transfer)?;
    }
    Ok(())
}

/// Where the goods are now or were, as far as it is ours. What is outside says less than the partner does.
fn place(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let source = tx.text(MODEL, *id, "source_id.kind")?;
        let target = tx.text(MODEL, *id, "target_id.kind")?;
        let is_partner = |kind: &str| kind == "supplier" || kind == "customer";
        let from = tx.link_label(MODEL, *id, "source_id")?;
        let to = tx.link_label(MODEL, *id, "target_id")?;
        let place = if is_partner(&source) {
            to
        } else if is_partner(&target) {
            from
        } else {
            format!("{from} → {to}")
        };
        tx.assign(MODEL, *id, "place", place)?;
    }
    Ok(())
}
