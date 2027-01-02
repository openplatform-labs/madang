//! The programs that carry messages between here and the outside, what they may do, and what goes through their hands.

use crate::def::builder::Builder;
use crate::def::field::{boolean, choice, datetime, integer, many2many, many2one, one2many, text};
use crate::def::receiver::{PartKind, Receiver};
use crate::domain::{Domain, field, my_company};
use crate::tx::notices::NOTICES;
use crate::tx::{DRAFTS, Tx, take_reply};
use crate::vals;
use mbase::{Error, Res};
use std::collections::BTreeMap;

pub(super) fn register(b: &mut Builder) {
    b.model("ir.task", "연결이 할 수 있는 일")
        .field("name", text("이름").required().indexed())
        .field("label", text("하는 일").required())
        .title("label")
        .order("name")
        .unique(&["name"], "이미 있는 일입니다.")
        .permit("base.system", "r", Domain::All)
        .end();
    b.model("ir.connection", "바깥 연결")
        .field("name", text("이름").required().tracked())
        .field("active", boolean("사용").default(true).tracked())
        .field(
            "company_id",
            many2one("회사", "res.company")
                .required()
                .default(my_company())
                .tracked(),
        )
        .field("task_ids", many2many("허락한 일", "ir.task").tracked())
        // Made with the connection. Everything that the connector does here is done with its rights.
        .field(
            "user_id",
            many2one("계정", "res.users").readonly().no_copy(),
        )
        // Only a hash, and still nobody's business.
        .field(
            "token_hash",
            text("토큰의 해시").groups(&[]).readonly().no_copy(),
        )
        .field(
            "token_made",
            datetime("토큰을 만든 때").readonly().no_copy(),
        )
        .field(
            "last_seen",
            datetime("마지막으로 연결한 때").readonly().no_copy(),
        )
        // Why it does nothing until an administrator has looked, see `Tx::check_record`.
        .field("stopped", datetime("멈춘 때").readonly().no_copy())
        .field("stop_reason", text("멈춘 까닭").readonly().no_copy())
        .field("compared", datetime("기록을 견준 때").readonly().no_copy())
        .field(
            "keeps_record",
            boolean("기록이 있음").groups(&[]).readonly().no_copy(),
        )
        .field(
            "last_out",
            text("마지막으로 내준 것").groups(&[]).readonly().no_copy(),
        )
        .field(
            "accepted_out",
            text("받아들인 발신 기록").groups(&[]).readonly().no_copy(),
        )
        .field(
            "accepted_in",
            text("받아들인 수신 기록").groups(&[]).readonly().no_copy(),
        )
        .order("name, id")
        .constraint(&["active", "company_id", "task_ids"], check_alone)
        .on_create(make_accounts)
        .on_change(&["name", "company_id"], follow)
        .permit("base.system", "cru", Domain::All)
        .end();
    b.extend("res.users")
        .field(
            "connection_ids",
            one2many("바깥 연결", "ir.connection", "user_id").readonly(),
        )
        .constraint(&["password", "connection_ids"], refuse_passwords)
        .end();
    register_boxes(b);
    b.receive(
        Receiver::new("mail.reply", "보낸 편지의 답장", take_reply)
            .required("reply", PartKind::Line)
            .required("sender", PartKind::Line)
            .part("subject", PartKind::Line)
            .part("body", PartKind::Text)
            .required("is_verified", PartKind::YesNo)
            .required("is_automatic", PartKind::YesNo),
    );
}

fn register_boxes(b: &mut Builder) {
    b.model("mail.inbox", "수신함")
        .field(
            "connection_id",
            many2one("연결", "ir.connection").required(),
        )
        .field("task", text("일").required())
        .field("key", text("요청의 키").required().indexed())
        .field("content", text("내용의 해시").required())
        .field("model", text("모델").required())
        .field("res_id", integer("번호").required())
        .field("date", datetime("때").required())
        .unique(&["connection_id", "task", "key"], "이미 받은 요청입니다.")
        .private_names()
        .closed()
        .end();
    let states = [
        ("waiting", "보낼 것"),
        ("taken", "보내는 중"),
        ("sent", "보냈음"),
        ("unsure", "갔는지 모름"),
        ("failed", "못 보냈음"),
        ("refused", "보낼 권한이 없음"),
    ];
    b.model("mail.outbox", "발신함")
        .field(
            "message_id",
            many2one("대화", "mail.message").on_delete_cascade(),
        )
        // Of a notice, which has no letter: the record, and whether its user has been there since.
        .field("model", text("모델"))
        .field("res_id", integer("번호").indexed())
        .field("is_over", boolean("본 뒤"))
        .field("company_id", many2one("회사", "res.company").required())
        .field("state", choice("상태", &states).required())
        // Who answers for it: whoever wrote it, or said that it goes again. Of a notice, whom it goes to.
        .field("user_id", many2one("사용자", "res.users").required())
        // So that a number that comes again after an old backup was put back isn't taken for the same message.
        .field("mark", text("표").required())
        .field("connection_id", many2one("연결", "ir.connection"))
        .field("tries", integer("보낸 횟수").default(0))
        .field("taken", datetime("가져간 때"))
        .field("not_before", datetime("이때부터"))
        .field("reason", text("까닭"))
        .unique_when(
            &["message_id"],
            field("message_id").is_set(),
            "이미 보낼 것에 있습니다.",
        )
        .private_names()
        .closed()
        .end();
}

fn make_accounts(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let name = tx.text("ir.connection", *id, "name")?;
        let company = tx.link("ir.connection", *id, "company_id")?;
        let groups = tx.search("res.groups", field("code").eq(super::EVERYBODY))?;
        let user = tx.create(
            "res.users",
            vals! {
                "name" => name,
                "login" => format!("__connection_{id}__"),
                "company_id" => company,
                "company_ids" => company.into_iter().collect::<Vec<i64>>(),
                "group_ids" => groups,
            },
        )?;
        tx.set("ir.connection", *id, "user_id", user)?;
    }
    Ok(())
}

fn follow(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let Some(user) = tx.link("ir.connection", *id, "user_id")? else {
            continue;
        };
        let company = tx.link("ir.connection", *id, "company_id")?;
        let vals = vals! {
            "name" => tx.text("ir.connection", *id, "name")?,
            "company_id" => company,
            "company_ids" => company.into_iter().collect::<Vec<i64>>(),
        };
        tx.write("res.users", &[user], vals)?;
    }
    Ok(())
}

/// Two that carry the same away could not tell what the other has sent if an old backup is put back.
fn check_alone(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !tx.flag("ir.connection", *id, "active")? {
            continue;
        }
        let company = tx.link("ir.connection", *id, "company_id")?;
        for task in tx.links("ir.connection", *id, "task_ids")? {
            let work = tx.text("ir.task", task, "name")?;
            if work == DRAFTS && tx.links("ir.connection", *id, "task_ids")?.len() > 1 {
                return Err(Error::Invalid(
                    "'AI 초안 쓰기'는 다른 일과 함께 허락할 수 없습니다. AI에게 줄 연결을 따로 만드십시오.".to_string(),
                ));
            }
            let is_shared = work.starts_with("receive/");
            if is_shared {
                continue;
            }
            let others = field("task_ids.name")
                .eq(work)
                .and(field("company_id").eq(company))
                .and(field("id").ne(*id));
            if let Some(other) = tx.find("ir.connection", others)? {
                let label = tx.text("ir.task", task, "label")?;
                let name = tx.text("ir.connection", other, "name")?;
                return Err(Error::Invalid(format!(
                    "'{label}'은(는) 이 회사의 '{name}' 연결이 이미 합니다. 이 일은 한 회사에서 연결 하나만 합니다."
                )));
            }
        }
    }
    Ok(())
}

/// A connector comes with its token. Nobody comes with the account.
fn refuse_passwords(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !tx.text("res.users", *id, "password")?.is_empty()
            && !tx.links("res.users", *id, "connection_ids")?.is_empty()
        {
            return Err(Error::Invalid(
                "바깥 연결의 계정으로는 로그인할 수 없어 비밀번호를 정하지 않습니다.".to_string(),
            ));
        }
    }
    Ok(())
}

/// What an administrator may allow, as the modules declare it now. What a module took with it isn't allowed any more when it
/// comes back.
pub(super) fn sync(tx: &mut Tx) -> Res<()> {
    let mut wanted: BTreeMap<String, String> = BTreeMap::new();
    wanted.insert(
        format!("send/{NOTICES}"),
        "새 소식을 채팅으로 알리기".to_string(),
    );
    wanted.insert(DRAFTS.to_string(), "AI 초안 쓰기".to_string());
    for model in tx.registry().models() {
        if model.talks.is_some() {
            let label = format!("{}의 말을 바깥으로 보내기", model.label);
            wanted.insert(format!("send/{}", model.name), label);
        }
    }
    for receiver in tx.registry().receivers.values() {
        let label = format!("받기: {}", receiver.label);
        wanted.insert(format!("receive/{}", receiver.name), label);
    }
    for service in tx.registry().services.values() {
        wanted.insert(format!("serve/{}", service.name), service.label.clone());
    }
    for id in tx.search("ir.task", Domain::All)? {
        match wanted.remove(&tx.text("ir.task", id, "name")?) {
            Some(label) if tx.text("ir.task", id, "label")? == label => {}
            Some(label) => tx.set("ir.task", id, "label", label)?,
            None => tx.delete("ir.task", &[id])?,
        }
    }
    for (name, label) in wanted {
        tx.create("ir.task", vals! { "name" => name, "label" => label })?;
    }
    Ok(())
}
