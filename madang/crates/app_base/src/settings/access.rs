//! Who may do what.

use crate::SYSTEM;
use crate::rail::USERS;
use mbase::Res;
use mkernel::{Builder, Tx, Value, field, text};
use mui::*;

const MODEL: &str = "ir.access";
const ACTS: [(&str, &str); 4] = [
    ("can_read", "보기"),
    ("can_create", "만들기"),
    ("can_update", "고치기"),
    ("can_delete", "삭제"),
];

/// A rule in words. The kernel knows only keys.
pub(super) fn register(b: &mut Builder) -> Res<()> {
    let mut acts = vec!["group_id"];
    acts.extend(ACTS.iter().map(|(right, _)| *right));
    b.extend(MODEL)
        .field("what", text("대상").compute(what, &["model"]))
        .field("who", text("적용").compute(who, &["group_id.name"]))
        .field("acts", text("내용").compute(says, &acts))
        .title("what")
        .search_by(&["what", "who", "key"])
        .done()
}

fn what(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let model = tx.text(MODEL, *id, "model")?;
        // A module that is gone may have left a rule behind.
        let label = match tx.registry().model(&model) {
            Ok(model) => model.label.clone(),
            Err(_) => model,
        };
        tx.assign(MODEL, *id, "what", label)?;
    }
    Ok(())
}

/// A rule without a group gives nothing to anybody. It limits what the other rules give.
fn who(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let who = match tx.link(MODEL, *id, "group_id")? {
            Some(_) => tx.get(MODEL, *id, "group_id.name")?,
            None => Value::from("모두에게 거는 제한"),
        };
        tx.assign(MODEL, *id, "who", who)?;
    }
    Ok(())
}

fn says(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut acts = Vec::new();
        for (right, word) in ACTS {
            if tx.flag(MODEL, *id, right)? {
                acts.push(word);
            }
        }
        let acts = acts.join(", ");
        let text = match tx.link(MODEL, *id, "group_id")? {
            _ if acts.is_empty() => String::new(),
            Some(_) => acts,
            None => format!("조건에 맞는 것만 {acts}"),
        };
        tx.assign(MODEL, *id, "acts", text)?;
    }
    Ok(())
}

pub(super) fn screens(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "접근 권한")
            .stage(USERS)
            .groups(&[SYSTEM])
            // Hundreds of them would hide what somebody looks for.
            .not_searched()
            .columns(&["what", "who", "acts"])
            .column(Column::new("model").label("모델").hide_narrow())
            .facet(Facet::new("given", "허용", field("group_id").is_set()).group("kind"))
            .facet(Facet::new("limit", "제한", field("group_id").is_empty()).group("kind"))
            .facet(Facet::new("archived", "꺼짐", field("active").eq(false)))
            .group_by(&["group_id", "model"])
            .new_button("새 권한"),
    );
    s.form(
        FormView::new(MODEL).facts(&["who", "acts"]).section(
            Section::new("main", "접근 권한")
                .note("모델의 이름은 같은 대상의 다른 권한에 적혀 있습니다.")
                .item(
                    Item::new("key")
                        .once()
                        .placeholder("sale.order/own.group/r"),
                )
                .item(Item::new("model").once().placeholder("sale.order"))
                .fields(&["group_id"])
                .fields(&["can_read", "can_create", "can_update", "can_delete"])
                .fields(&["active"])
                .item(Item::new("declared").when(field("declared").eq(true))),
        ),
    );
}
