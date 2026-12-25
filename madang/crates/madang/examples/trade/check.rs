//! Inspection, a later module: it adds a section, a column and a step to the screens of the order.

use crate::delivery;
use crate::order::{self, CLERK, refuse};
use mbase::Res;
use mkernel::*;
use mui::*;

pub const MODEL: &str = "trade.check";

pub fn register(b: &mut Builder) -> Res<()> {
    let results = [("open", "검수 전"), ("pass", "합격"), ("fail", "불합격")];
    b.model(MODEL, "검수")
        .field(
            "delivery_id",
            many2one("납품", delivery::MODEL)
                .required()
                .on_delete_cascade(),
        )
        .field(
            "order_id",
            many2one("주문", order::MODEL)
                .required()
                .on_delete_cascade(),
        )
        .field("result", choice("결과", &results).default("open").tracked())
        .field("note", multiline("의견"))
        .permit(CLERK, "cru", Domain::All)
        .done()?;
    b.extend(delivery::MODEL)
        .field("check_ids", one2many("검수", MODEL, "delivery_id"))
        .before("ship", refuse_unchecked)
        .on_create(plan)
        .done()?;
    b.extend(order::MODEL)
        .field("needs_check", boolean("검수 필요"))
        .field("standard", text("검수 기준"))
        .field("check_ids", one2many("검수", MODEL, "order_id"))
        .done()
}

fn plan(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.flag(delivery::MODEL, *id, "order_id.needs_check")? {
            let order = tx.link(delivery::MODEL, *id, "order_id")?;
            tx.create(MODEL, vals! { "delivery_id" => *id, "order_id" => order })?;
        }
    }
    Ok(())
}

fn refuse_unchecked(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let left = field("delivery_id")
        .is_in(ids.to_vec())
        .and(field("result").ne("pass"));
    if tx.count(MODEL, left)? > 0 {
        return refuse("검수에 합격해야 내보낼 수 있습니다.");
    }
    Ok(())
}

pub fn screens(s: &mut Screens) {
    s.tones(
        MODEL,
        "result",
        &[("pass", Tone::Good), ("fail", Tone::Bad)],
    );
    s.list(
        ListView::new(MODEL, "검수")
            .stage("stock")
            .columns(&["delivery_id", "order_id", "order_id.partner_id", "result"])
            .facet_each("result")
            .todo("result:open")
            .no_new_button(),
    );
    s.form(
        FormView::new(MODEL)
            .title("delivery_id")
            .track("result", &["fail"])
            .facts(&["order_id", "order_id.partner_id"])
            .flow_of("order_id")
            .section(
                Section::new("main", "검수")
                    .fields(&["delivery_id", "result"])
                    .item(
                        Item::new("order_id.standard")
                            .label("검수 기준")
                            .when(field("order_id.standard").is_set()),
                    )
                    .item(Item::new("note").wide()),
            ),
    );
    s.change_list(order::MODEL, |list| {
        list.after("partner_id")
            .column(Column::new("needs_check").hide_narrow())
    });
    s.change_form(order::MODEL, |form| {
        let needs_check = || field("needs_check").eq(true);
        form.after("main")
            .section(
                Section::new("check", "검수").fields(&["needs_check"]).item(
                    Item::new("standard")
                        .when(needs_check())
                        .required_when(needs_check()),
                ),
            )
            .after("order")
            .step(
                Step::new("check", "검수", "check_ids").hint("검수가 필요하면 확정할 때 생깁니다."),
            )
    });
}
