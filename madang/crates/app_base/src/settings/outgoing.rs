//! What of a document may go to a machine that writes drafts. Nothing, until somebody says so here.

use crate::SYSTEM;
use crate::rail::CONNECTIONS;
use mbase::Res;
use mkernel::{Builder, Tx, field, text};
use mui::*;

const MODEL: &str = "ir.outgoing";

/// In words. The kernel knows only keys.
pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .field(
            "says",
            text("보낼 것").compute(says, &["model", "what", "field"]),
        )
        .title("says")
        .search_by(&["says", "model", "field"])
        .done()
}

fn says(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let model = tx.text(MODEL, *id, "model")?;
        let name = tx.text(MODEL, *id, "field")?;
        let is_letters = tx.text(MODEL, *id, "what")? == "letters";
        let reg = tx.registry();
        // A module that is gone may have left it behind.
        let part = match reg.field(&model, &name) {
            _ if is_letters => "바깥 대화의 글".to_string(),
            Ok(field) => field.label.clone(),
            Err(_) => name,
        };
        let label = match reg.model(&model) {
            Ok(model) => model.label.clone(),
            Err(_) => model,
        };
        tx.assign(MODEL, *id, "says", format!("{label}: {part}"))?;
    }
    Ok(())
}

pub(super) fn admin(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "AI에 보낼 것")
            .stage(CONNECTIONS)
            .groups(&[SYSTEM])
            .columns(&["says", "model", "field"])
            .facet(Facet::new("letters", "바깥 대화", field("what").eq("letters")))
            .group_by(&["model"])
            .new_button("새로 정하기")
            .empty("아무것도 나가지 않습니다. 정한 것만, 초안을 부탁한 사람이 볼 수 있을 때 AI에 갑니다."),
    );
    s.form(
        FormView::new(MODEL).section(
            Section::new("main", "AI에 보낼 것")
                .note("정한 것은 회사 바깥으로 나갑니다. 초안을 부탁한 사람이 볼 수 없는 것은 정해도 나가지 않습니다. 모델의 이름은 '접근 권한'에 적혀 있고, 항목의 이름을 모르면 아무 글이나 적고 저장해 보십시오. 고를 수 있는 이름을 알려 드립니다.")
                .item(Item::new("model").placeholder("sale.order"))
                .fields(&["what"])
                .item(
                    Item::new("field")
                        .placeholder("note")
                        .when(field("what").eq("field")),
                ),
        ),
    );
}
