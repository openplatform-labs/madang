//! The models that the platform itself needs. `app_base` adds to them what an office needs.

mod connections;
mod drafts;
mod extras;
mod rights;

use crate::def::builder::Builder;
use crate::def::field::{
    boolean, choice, date, datetime, integer, many2many, many2one, multiline, one2many, text,
};
use crate::def::rules::{Access, numbered};
use crate::domain::{Domain, field, my_companies, my_company};
use crate::tx::{Note, Tx};
use crate::vals;
use mbase::{Date, Error, Res, Zone};

/// Who makes what no person makes. It can't log in.
pub(crate) const SYSTEM_USER: i64 = 1;
/// The group of the administrators, which counts only in their own channel.
pub(crate) const ADMINS: &str = "base.system";
/// The group of all who may log in.
pub(crate) const EVERYBODY: &str = "base.user";

pub(crate) fn register(b: &mut Builder) {
    b.group("base.user", "내부 사용자", &[]);
    b.group("base.system", "시스템 관리자", &["base.user"]);
    register_people(b);
    register_access(b);
    register_sequences(b);
    register_records(b);
    register_history(b);
    register_messages(b);
    register_activities(b);
    register_news(b);
    drafts::register(b);
    extras::register(b);
    connections::register(b);
}

fn register_people(b: &mut Builder) {
    b.model("res.company", "회사")
        .field("name", text("회사 이름").required())
        .field("active", boolean("사용").default(true))
        .field("zone", text("시간대").required().default("+09:00"))
        .unique(&["name"], "같은 이름의 회사가 이미 있습니다.")
        .constraint(&["zone"], check_zone)
        .permit("base.user", "r", field("id").is_in(my_companies()))
        .permit("base.system", "cru", Domain::All)
        .end();
    b.model("res.users", "사용자")
        .field("name", text("이름").required())
        .field("login", text("로그인").required().indexed().no_copy())
        // A hash, and still nobody's business.
        .field("password", text("비밀번호").groups(&[]).no_copy())
        .field("active", boolean("사용").default(true))
        // Where a connector tells them what is new. Whoever writes another's here would hear of their records.
        .field(
            "chat_id",
            text("채팅 계정")
                .help("채팅 서비스가 정한 계정의 번호입니다. 적으면 새 소식이 있는 문서의 번호와 링크가 채팅으로 갑니다.")
                .groups(&[ADMINS])
                .no_copy(),
        )
        .field(
            "company_id",
            many2one("기본 회사", "res.company")
                .required()
                .default(my_company()),
        )
        .field(
            "company_ids",
            many2many("일하는 회사", "res.company").default(my_company()),
        )
        .field("group_ids", many2many("그룹", "res.groups"))
        // Of a customer. Only a module makes such an account, and it stays one.
        .field("is_outsider", boolean("고객의 계정").readonly().no_copy())
        .order("name")
        .search_by(&["name", "login"])
        .unique(&["login"], "'로그인'이 같은 사용자가 이미 있습니다.")
        .unique(&["chat_id"], "'채팅 계정'이 같은 사용자가 이미 있습니다.")
        .constraint(&["chat_id"], check_chat)
        .constraint(&["company_id", "company_ids"], check_companies)
        .permit("base.user", "r", Domain::All)
        .permit("base.system", "crud", Domain::All)
        // They are none of us, so nobody finds them where somebody of us is chosen or given rights.
        .restrict("crud", field("is_outsider").eq(false))
        .end();
    b.model("res.groups", "그룹")
        .field("code", text("코드").required().indexed().no_copy())
        .field("name", text("이름").required())
        .field("implied_ids", many2many("포함하는 그룹", "res.groups"))
        .order("code")
        .unique(&["code"], "이미 있는 그룹 코드입니다.")
        .permit("base.user", "r", Domain::All)
        .permit("base.system", "cru", Domain::All)
        .end();
}

fn register_access(b: &mut Builder) {
    b.model("ir.access", "접근 권한")
        .field("key", text("키").required().indexed().no_copy())
        .field("model", text("모델").required().indexed())
        .field(
            "group_id",
            many2one("그룹", "res.groups").on_delete_cascade(),
        )
        .field(Access::Create.column(), boolean("만들기"))
        .field(Access::Read.column(), boolean("보기"))
        .field(Access::Update.column(), boolean("고치기"))
        .field(Access::Delete.column(), boolean("삭제"))
        .field("active", boolean("사용").default(true))
        .field(
            "declared",
            boolean("프로그램에서 정한 권한").readonly().no_copy(),
        )
        // Which condition the program had for it, see `rights`.
        .field("terms", text("조건").readonly().no_copy())
        .title("key")
        .order("model, key")
        .unique(&["key"], "이미 있는 키입니다.")
        .constraint(&["model"], check_model)
        .permit("base.system", "crud", Domain::All)
        .end();
}

fn register_sequences(b: &mut Builder) {
    b.model("ir.sequence", "번호 규칙")
        .field("name", text("이름").required())
        .field("code", text("코드").required().indexed())
        .field("company_id", many2one("회사", "res.company"))
        .field(
            "prefix",
            text("머리말").help("{year} {yy} {month} {day}를 쓸 수 있습니다."),
        )
        .field("padding", integer("자릿수").default(5))
        .field("yearly", boolean("해마다 1부터"))
        .field("next", integer("다음 번호").default(1).no_copy())
        .field(
            "year_ids",
            one2many("연도별 번호", "ir.sequence.year", "sequence_id"),
        )
        .order("code, company_id")
        .unique(
            &["code", "company_id"],
            "이 회사의 같은 번호 규칙이 이미 있습니다.",
        )
        .constraint(&["prefix", "padding", "next"], check_sequence)
        .permit("base.system", "cru", Domain::All)
        .end();
    b.model("ir.sequence.year", "연도별 번호")
        .field(
            "sequence_id",
            many2one("번호 규칙", "ir.sequence")
                .required()
                .on_delete_cascade(),
        )
        .field("year", integer("연도").required())
        .field("next", integer("다음 번호").default(1))
        .order("sequence_id, year desc")
        .unique(&["sequence_id", "year"], "이 연도의 번호가 이미 있습니다.")
        .permit("base.system", "cru", Domain::All)
        .end();
}

fn register_records(b: &mut Builder) {
    b.model("ir.setting", "설정")
        .field("key", text("키").required().indexed())
        // One of them is the key that forms are signed with.
        .field("value", multiline("값").groups(&[]))
        .title("key")
        .unique(&["key"], "이미 있는 설정입니다.")
        .end();
    b.model("ir.xid", "기본 자료의 이름")
        .field("name", text("이름").required().indexed())
        .field("model", text("모델"))
        .field("res_id", integer("번호").indexed())
        .unique(&["name"], "이미 있는 이름입니다.")
        .end();
}

fn register_history(b: &mut Builder) {
    let kinds = [
        ("created", "생성"),
        ("changed", "변경"),
        ("note", "메모"),
        ("rule", "자동화"),
        ("extra", "더한 항목"),
    ];
    b.model("mail.log", "이력")
        .field("model", text("모델").required())
        .field("res_id", integer("번호").indexed())
        .field("kind", choice("종류", &kinds).required())
        .field("body", multiline("내용"))
        .field("user_id", many2one("사용자", "res.users"))
        .field("date", datetime("때").required())
        .field(
            "change_ids",
            one2many("바뀐 값", "mail.log.change", "log_id"),
        )
        .order("id desc")
        .end();
    b.model("mail.log.change", "바뀐 값")
        .field(
            "log_id",
            many2one("이력", "mail.log").required().on_delete_cascade(),
        )
        .field("field", text("필드").required())
        .field("old", multiline("이전"))
        .field("new", multiline("이후"))
        // Instead of these two for a one2many or many2many, since not everybody may read the names in there.
        .field("old_links", multiline("이전 연결"))
        .field("new_links", multiline("이후 연결"))
        .end();
}

/// What is said with people outside. A model of its own, so that a note can't become a letter by one wrong value.
fn register_messages(b: &mut Builder) {
    let ways = [("in", "받음"), ("out", "보냄")];
    let doubts = [
        ("unverified", "보낸 사람이 확인되지 않음"),
        ("stranger", "다른 주소에서 옴"),
        ("automatic", "저절로 보낸 것"),
        ("late", "기한이 지남"),
    ];
    b.model("mail.message", "바깥 대화")
        .field("model", text("모델").required())
        .field("res_id", integer("번호").required().indexed())
        .field("company_id", many2one("회사", "res.company").required())
        .field("way", choice("방향", &ways).required())
        .field("sender", text("보낸 사람"))
        .field("receiver", text("받는 사람"))
        .field("subject", text("제목"))
        .field("body", multiline("내용"))
        .field("user_id", many2one("사용자", "res.users"))
        .field("date", datetime("때").required())
        .field(
            "answers_id",
            many2one("답한 편지", "mail.message")
                .indexed()
                .on_delete_cascade(),
        )
        .field("held", choice("의심스러운 까닭", &doubts))
        .field("kept_by_id", many2one("붙인 사람", "res.users"))
        .order("id desc")
        .private_names()
        .closed()
        .end();
    b.model("mail.address", "답장 주소")
        .field(
            "message_id",
            many2one("편지", "mail.message")
                .required()
                .on_delete_cascade(),
        )
        .field("hash", text("해시").required().indexed())
        .field("until", datetime("이때까지").required())
        .unique(&["hash"], "이미 있는 답장 주소입니다.")
        .private_names()
        .closed()
        .end();
}

/// What people have to do about records. Who may read the record may read it, so it has no rights of its own.
fn register_activities(b: &mut Builder) {
    let states = [("open", "할 일"), ("done", "끝냄"), ("dropped", "그만둠")];
    b.model("mail.activity", "할 일")
        .field("model", text("모델").required())
        .field("res_id", integer("번호").required().indexed())
        .field("what", text("할 일").required())
        .field("due", date("기한").required())
        .field(
            "user_id",
            many2one("맡은 사람", "res.users").required().indexed(),
        )
        .field("author_id", many2one("맡긴 사람", "res.users").required())
        .field("state", choice("상태", &states).required().default("open"))
        .field("closed_at", datetime("끝난 때"))
        .field("closed_by_id", many2one("끝낸 사람", "res.users"))
        .order("due, id")
        .private_names()
        .closed()
        .end();
}

/// Whom to tell about a record, and what they haven't looked at yet. News have no words of their own, only where these are.
fn register_news(b: &mut Builder) {
    let person = |label| {
        many2one(label, "res.users")
            .required()
            .indexed()
            .on_delete_cascade()
    };
    b.model("mail.follower", "따르는 사람")
        .field("model", text("모델").required())
        .field("res_id", integer("번호").required().indexed())
        .field("user_id", person("사용자"))
        .unique(&["user_id", "model", "res_id"], "이미 따르고 있습니다.")
        .private_names()
        .closed()
        .end();
    let kinds = [
        ("log", "이력"),
        ("letter", "바깥 대화"),
        ("given", "맡은 할 일"),
        ("closed", "끝난 할 일"),
        ("draft", "초안"),
    ];
    b.model("mail.news", "알림")
        .field("user_id", person("받는 사람"))
        .field("model", text("모델").required())
        .field("res_id", integer("번호").required().indexed())
        .field("kind", choice("종류", &kinds).required())
        .field("source", integer("기록의 번호").required())
        .field("author_id", many2one("한 사람", "res.users").required())
        .field("date", datetime("때").required())
        .order("id desc")
        .private_names()
        .closed()
        .end();
}

fn check_zone(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        Zone::parse(&tx.text("res.company", *id, "zone")?)?;
    }
    Ok(())
}

fn check_chat(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx
            .text("res.users", *id, "chat_id")?
            .chars()
            .any(|it| it.is_whitespace() || it.is_control())
        {
            return Err(Error::Invalid(
                "'채팅 계정'에는 빈칸을 쓸 수 없습니다.".to_string(),
            ));
        }
    }
    Ok(())
}

fn check_companies(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let company = tx.link("res.users", *id, "company_id")?;
        let companies = tx.links("res.users", *id, "company_ids")?;
        if company.is_some_and(|company| !companies.contains(&company)) {
            return Err(Error::Invalid(
                "기본 회사는 일하는 회사에 들어 있어야 합니다.".to_string(),
            ));
        }
    }
    Ok(())
}

fn check_model(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let model = tx.text("ir.access", *id, "model")?;
        if !tx.registry().has_model(&model) {
            return Err(Error::Invalid(format!("{model} 모델이 없습니다.")));
        }
        if tx.registry().is_closed(&model) {
            return Err(Error::Invalid(
                "이 모델의 권한은 문서마다 정해져 있어 여기서 줄 수 없습니다.".to_string(),
            ));
        }
    }
    Ok(())
}

fn check_sequence(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let prefix = tx.text("ir.sequence", *id, "prefix")?;
        let padding = tx.int("ir.sequence", *id, "padding")?;
        numbered(&prefix, padding, 1, Date::EPOCH)?;
        if tx.int("ir.sequence", *id, "next")? < 1 || padding < 0 {
            return Err(Error::Invalid(
                "번호는 1부터이고 자릿수는 0 이상입니다.".to_string(),
            ));
        }
    }
    Ok(())
}

/// Brings the records of the platform in line with what the modules declare. Changes nothing if they are already.
pub(crate) fn sync(tx: &mut Tx, news: &mut Vec<Note>) -> Res<()> {
    let company = tx.seed("base.company", "res.company", vals! { "name" => "내 회사" })?;
    let system = tx.seed(
        "base.system_user",
        "res.users",
        vals! {
            "name" => "시스템",
            "login" => "__system__",
            "company_id" => company,
            "company_ids" => vec![company],
        },
    )?;
    if system != SYSTEM_USER {
        return Err(Error::Bug("the first user is not the system".to_string()));
    }
    rights::sync_groups(tx, news)?;
    rights::sync_rules(tx, news)?;
    connections::sync(tx)?;
    for sequence in &tx.registry().sequences {
        tx.seed(
            &format!("sequence/{}", sequence.code),
            "ir.sequence",
            vals! {
                "code" => sequence.code.as_str(),
                "name" => sequence.label.as_str(),
                "prefix" => sequence.prefix.as_str(),
                "padding" => sequence.padding,
                "yearly" => sequence.yearly,
            },
        )?;
    }
    for seed in &tx.registry().seeds {
        tx.call_start(*seed)?;
    }
    Ok(())
}
