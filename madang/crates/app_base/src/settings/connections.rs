//! The connectors that an administrator lets in, what each may do, and its token.

use crate::rail::CONNECTIONS;
use crate::{SYSTEM, refuse};
use mbase::Res;
use mkernel::{Action, Builder, Outcome, Tx, Vals, field, related, vals};
use mui::*;

const MODEL: &str = "ir.connection";
const DIALOG: &str = "base.connection_token";

pub(super) fn register(b: &mut Builder) -> Res<()> {
    let of_admin = |action: Action| action.groups(&[SYSTEM]);
    b.extend(MODEL)
        .field("group_ids", related("그룹", "user_id.group_ids").editable())
        .action(
            of_admin(Action::new("new_token", "토큰 만들기", make))
                .visible_when(field("token_made").is_empty()),
        )
        .action(
            of_admin(Action::new("renew_token", "토큰 새로 만들기", make))
                .visible_when(field("token_made").is_set())
                .ask("토큰을 새로 만들까요? 지금 쓰는 토큰은 바로 끊깁니다."),
        )
        .action(
            of_admin(Action::new("drop_token", "토큰 없애기", remove))
                .visible_when(field("token_made").is_set())
                .ask("토큰을 없앨까요? 연결 프로그램이 더는 아무것도 주고받지 못합니다."),
        )
        .action(of_admin(Action::new("keep_token", "적어 두었습니다", kept)))
        .done()
}

fn only_one(ids: &[i64]) -> Res<i64> {
    match ids {
        [id] => Ok(*id),
        _ => Err(refuse("연결 하나를 고르십시오.")),
    }
}

fn make(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let id = only_one(ids)?;
    let token = tx.new_token(id)?;
    tx.post(
        MODEL,
        id,
        "토큰을 만들었습니다. 앞의 토큰이 있었으면 끊겼습니다.",
    )?;
    Ok(Outcome::Dialog {
        name: DIALOG.to_string(),
        args: vals! { "token" => token },
    })
}

fn remove(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let id = only_one(ids)?;
    tx.drop_token(id)?;
    tx.post(MODEL, id, "토큰을 없앴습니다.")?;
    Ok(Outcome::Notice("토큰을 없앴습니다.".to_string()))
}

/// The button of the dialog. There is nothing left to do.
fn kept(_: &mut Tx, _: &[i64], _: &Vals) -> Res<Outcome> {
    Ok(Outcome::Done)
}

pub(super) fn admin(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "바깥 연결")
            .stage(CONNECTIONS)
            .groups(&[SYSTEM])
            .columns(&["name", "company_id", "task_ids", "last_seen"])
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .new_button("새 연결")
            .empty("메일처럼 바깥과 주고받는 연결 프로그램이 없습니다. 연결을 만들고 토큰을 연결 프로그램에 줍니다."),
    );
    s.form(
        FormView::new(MODEL)
            .no_copy()
            .no_delete()
            .facts(&["last_seen"])
            .hide_when("new_token", field("token_made").is_empty()) // the warning has the button
            .hide("keep_token")
            .warning_with(
                Tone::Info,
                "토큰이 없어 연결 프로그램이 아직 들어올 수 없습니다.",
                field("token_made").is_empty(),
                "new_token",
            )
            .section(
                Section::new("main", "연결")
                    .note("메일이나 채팅과 이야기하는 것은 따로 도는 연결 프로그램입니다. 이 토큰으로 이 회사의 허락한 일만 합니다.")
                    .fields(&["name", "company_id"])
                    .item(Item::new("task_ids").wide())
                    .fields(&["last_seen", "token_made"]),
            )
            .section(
                Section::new("rights", "권한")
                    .note("받은 것으로 문서를 만들 때 이 그룹의 권한으로 합니다. 이 계정으로는 로그인할 수 없습니다.")
                    .item(Item::new("group_ids").wide().when(field("id").is_set())),
            ),
    );
    s.button(MODEL, "new_token", Button::new().icon(Icon::Lock));
    s.button(MODEL, "drop_token", Button::new().danger());
    s.dialog(
        DialogView::new(DIALOG, "새 토큰", MODEL)
            .note("지금 한 번만 보입니다. 모두 복사해서 연결 프로그램의 토큰 파일에 넣으십시오. 잃어버리면 새로 만듭니다.")
            .param(Param::multiline("token", "토큰"))
            .run("keep_token", "적어 두었습니다"),
    );
}
