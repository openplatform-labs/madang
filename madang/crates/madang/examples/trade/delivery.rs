//! What goes out for an order. This module knows the order, and the order knows nothing about it.

use crate::order::{self, CLERK};
use mbase::Res;
use mkernel::*;

pub const MODEL: &str = "trade.delivery";

pub fn register(b: &mut Builder) -> Res<()> {
    b.sequence(Sequence::new(MODEL, "납품", "D{yy}{month}-"));
    b.model(MODEL, "납품")
        .field("name", text("번호").readonly().no_copy().numbered(MODEL))
        .field(
            "order_id",
            many2one("주문", order::MODEL)
                .required()
                .on_delete_cascade(),
        )
        .field(
            "partner_id",
            related("거래처", "order_id.partner_id").stored(),
        )
        .field("due", related("납기", "order_id.due").stored())
        .field(
            "state",
            choice(
                "상태",
                &[("ready", "준비"), ("done", "출고"), ("cancel", "취소")],
            )
            .default("ready")
            .readonly()
            .tracked(),
        )
        .field("shipped", date("출고일").readonly())
        .field("boxes", integer("상자"))
        .field("carrier", text("운송사"))
        .order("due, id")
        .action(Action::new("ship", "출고", ship).visible_when(field("state").eq("ready")))
        .permit(CLERK, "ru", field("order_id").allows(Access::Read))
        .done()?;
    b.extend(order::MODEL)
        .field("delivery_ids", one2many("납품", MODEL, "order_id"))
        .on_change(&["state"], follow)
        .done()
}

fn follow(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        match tx.text(order::MODEL, *id, "state")?.as_str() {
            "open" => {
                tx.create(MODEL, vals! { "order_id" => *id })?;
            }
            "cancel" => {
                let open = field("order_id").eq(*id).and(field("state").eq("ready"));
                let open = tx.search(MODEL, open)?;
                tx.write(MODEL, &open, vals! { "state" => "cancel" })?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn ship(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let vals = vals! {
        "state" => "done",
        "shipped" => tx.today(),
        "boxes" => args.value("boxes"),
        "carrier" => args.text("carrier"),
    };
    tx.write(MODEL, ids, vals)?;
    Ok(Outcome::Notice(format!("{}건을 내보냈습니다.", ids.len())))
}
