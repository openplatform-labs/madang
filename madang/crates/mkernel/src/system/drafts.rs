//! What a machine writes for people, and what may leave for it.

use crate::def::builder::Builder;
use crate::def::field::{choice, datetime, integer, many2one, multiline, text};
use crate::def::registry::Registry;
use crate::domain::Domain;
use crate::tx::{Tx, may_leave};
use mbase::{Error, Res};

const ALLOWED: &str = "ir.outgoing";

pub(super) fn register(b: &mut Builder) {
    let whats = [("field", "문서의 항목"), ("letters", "바깥 대화의 글")];
    b.model(ALLOWED, "AI에 보낼 것")
        .field("model", text("모델").required().indexed().tracked())
        .field(
            "what",
            choice("무엇", &whats).required().default("field").tracked(),
        )
        .field("field", text("항목").tracked())
        .title("model")
        .order("model, what, field")
        .unique(&["model", "field"], "이미 정한 항목입니다.")
        .constraint(&["model", "what", "field"], check_outgoing)
        .permit("base.system", "crud", Domain::All)
        .end();
    let states = [
        ("waiting", "기다림"),
        ("taken", "쓰는 중"),
        ("done", "씀"),
        ("failed", "못 씀"),
    ];
    b.model("mail.draft", "AI가 쓴 초안")
        .field("model", text("모델").required())
        .field("res_id", integer("번호").required().indexed())
        .field("company_id", many2one("회사", "res.company").required())
        .field(
            "user_id",
            many2one("부탁한 사람", "res.users")
                .required()
                .indexed()
                .on_delete_cascade(),
        )
        .field("ask", multiline("부탁한 말").required())
        .field("state", choice("상태", &states).required())
        // As in the outbox.
        .field("mark", text("표").required())
        .field("connection_id", many2one("연결", "ir.connection"))
        .field("tries", integer("쓴 횟수").default(0))
        .field("taken", datetime("가져간 때"))
        .field("not_before", datetime("이때부터"))
        .field("reason", text("까닭"))
        .field("basis", multiline("보고 쓴 것"))
        .field("body", multiline("글"))
        .field("date", datetime("부탁한 때").required())
        .order("id desc")
        .private_names()
        .closed()
        .end();
}

/// Said here rather than found out when something should leave.
fn check_outgoing(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let refuse = |text: String| Err(Error::Invalid(text));
    for id in ids {
        let model = tx.text(ALLOWED, *id, "model")?;
        let name = tx.text(ALLOWED, *id, "field")?;
        let reg = tx.registry();
        let is_own = ["ir.", "mail.", "res."]
            .iter()
            .any(|it| model.starts_with(it));
        if !reg.has_model(&model) || reg.is_closed(&model) || is_own {
            return refuse(format!("{model} 모델의 것은 보낼 수 없습니다."));
        }
        if tx.text(ALLOWED, *id, "what")? == "letters" {
            if !name.is_empty() {
                return refuse("바깥 대화의 글을 보낼 때는 '항목'을 비우십시오.".to_string());
            }
            continue;
        }
        if name.is_empty() {
            return refuse(format!(
                "보낼 '항목'의 이름을 적으십시오. {}",
                choices(reg, &model)?
            ));
        }
        if !reg.field(&model, &name).is_ok_and(may_leave) {
            return refuse(format!(
                "{model}의 '{name}'은(는) 보낼 수 있는 항목이 아닙니다. {}",
                choices(reg, &model)?
            ));
        }
    }
    Ok(())
}

/// Nobody knows the names by heart, and no screen has them.
fn choices(reg: &Registry, model: &str) -> Res<String> {
    let names: Vec<String> = reg
        .fields(model)?
        .into_iter()
        .filter(|def| may_leave(def))
        .map(|def| format!("{}({})", def.name, def.label))
        .collect();
    Ok(format!("고를 수 있는 항목: {}", names.join(", ")))
}
