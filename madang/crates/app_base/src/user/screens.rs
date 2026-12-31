use super::{MODEL, people};
use crate::rail::USERS;
use mkernel::{field, me};
use mui::*;

/// The office knows its people by name and lets each change the own password. Who may do what is not its business.
pub(crate) fn screens(s: &mut Screens) {
    s.form(
        FormView::new(MODEL)
            .no_create()
            .no_copy()
            .no_delete()
            .next("change_password")
            .section(
                Section::new("main", "사용자")
                    .fields(&["name"])
                    .item(Item::new("email").input(InputKind::Email))
                    .item(Item::new("phone").input(InputKind::Tel)),
            ),
    );
    own_password(s);
}

fn own_password(s: &mut Screens) {
    s.button(
        MODEL,
        "change_password",
        Button::new().icon(Icon::Lock).asks("base.change_password"),
    );
    s.dialog(
        DialogView::new("base.change_password", "비밀번호 바꾸기", MODEL)
            .param(Param::current_password("current", "지금 비밀번호"))
            .param(Param::new_password("password", "새 비밀번호"))
            .run("change_password", "바꾸기"),
    );
}

pub(crate) fn admin(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "사용자")
            .stage(USERS)
            .only(people())
            .columns(&["name", "login", "email", "company_id"])
            .column(Column::new("group_ids").hide_narrow())
            .facet(Facet::new("me", "나", field("id").eq(me())))
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .new_button("새 사용자"),
    );
    s.form(
        FormView::new(MODEL)
            .facts(&["login", "email"])
            .next("change_password")
            .hide_when("reset_password", field("has_password").ne(true)) // the warning has the button
            .warning_with(
                Tone::Warn,
                "비밀번호가 없어 아직 로그인할 수 없습니다.",
                field("has_password").ne(true),
                "reset_password",
            )
            .section(
                Section::new("main", "사용자")
                    .fields(&["name", "login"])
                    .item(Item::new("email").input(InputKind::Email))
                    .item(Item::new("phone").input(InputKind::Tel))
                    .fields(&["chat_id"]),
            )
            .section(
                Section::new("rights", "권한")
                    .note("한 사람이 여러 그룹에 들 수 있습니다. 그룹을 고를 때 하는 일이 함께 보입니다.")
                    .item(Item::new("group_ids").wide())
                    .fields(&["company_id", "company_ids"]),
            ),
    );
    own_password(s);
    s.button(
        MODEL,
        "reset_password",
        Button::new().icon(Icon::Lock).asks("base.reset_password"),
    );
    s.dialog(
        DialogView::new("base.reset_password", "비밀번호 새로 정하기", MODEL)
            .note("새 비밀번호를 이 사람에게 직접 알려 주십시오.")
            .param(Param::new_password("password", "새 비밀번호"))
            .run("reset_password", "정하기"),
    );
}
