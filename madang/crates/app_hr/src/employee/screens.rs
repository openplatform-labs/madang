use super::{MODEL, lost_boss, working};
use crate::PEOPLE;
use app_base::user;
use mbase::Res;
use mkernel::*;
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    tones(s);
    list(s);
    form(s);
    leaving(s);
}

/// The administration knows an employee as the owner of an account, and nothing about the job but where it is.
pub(crate) fn admin(s: &mut Screens) {
    tones(s);
    s.list(
        ListView::new(MODEL, "사원의 계정")
            .stage(PEOPLE)
            .columns(&["name", "department_id", "user_id"])
            .column(Column::new("company_id").hide_narrow())
            .column(Column::new("state").hide_narrow())
            .facet_each("state")
            .facet(no_account())
            .selected(&["state:working"])
            .group_by(&["department_id"])
            .no_new_button()
            .empty("사원이 없습니다. 사원은 업무 창구에서 인사가 더합니다."),
    );
    s.form(
        FormView::new(MODEL)
            .track("state", &[])
            .no_create()
            .no_copy()
            .no_delete()
            .section(
                Section::new("main", "사원의 계정")
                    .note("입사, 퇴사와 인사 정보는 업무 창구에서 인사가 정합니다.")
                    .fields(&["name", "department_id", "company_id", "user_id"]),
            ),
    );
    accounts(s);
}

fn tones(s: &mut Screens) {
    s.tones(MODEL, "state", &[("working", Tone::Good)]);
}

fn no_account() -> Facet {
    Facet::new(
        "no_account",
        "계정 없음",
        working().and(field("user_id").is_empty()),
    )
}

fn list(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "사원")
            .stage(PEOPLE)
            .columns(&["name", "department_id", "title", "phone", "email"])
            .column(Column::new("code").hide_narrow())
            .column(Column::new("hired_on").hide_narrow())
            .column(Column::new("state").hide_narrow())
            .facet_each("state")
            .facet(Facet::new("lost_boss", "상사가 퇴사함", lost_boss()))
            .facet(no_account())
            .selected(&["state:working"])
            .group_by(&["department_id", "manager_id", "title"])
            .new_button("새 사원")
            .empty("사원이 없습니다."),
    );
}

fn form(s: &mut Screens) {
    s.form(
        FormView::new(MODEL)
            .track("state", &[])
            .no_copy()
            .facts(&["department_id", "title"])
            .warning(
                Tone::Warn,
                "상사가 퇴사했습니다. 새 상사를 정하십시오.",
                lost_boss(),
            )
            .section(
                Section::new("main", "사원")
                    .fields(&["name", "department_id", "title", "manager_id"])
                    .item(Item::new("email").input(InputKind::Email))
                    .item(Item::new("phone").input(InputKind::Tel))
                    .fields(&["company_id"]),
            )
            .section(
                Section::new("job", "인사")
                    .note("주민등록번호, 집 주소, 개인 전화는 적지 않습니다.")
                    .fields(&["code", "grade", "hired_on", "left_on", "user_id"]),
            )
            .lines(
                Lines::new("report_ids", "팀원")
                    .columns(&["name", "department_id", "title", "state"])
                    .when(field("report_ids").is_set())
                    .readonly(),
            ),
    );
}

fn asks(s: &mut Screens, asks: &[(&str, &str)]) {
    for (action, dialog) in asks {
        s.button(MODEL, action, Button::new().asks(dialog));
    }
}

fn leaving(s: &mut Screens) {
    asks(s, &[("leave", "hr.leave"), ("come_back", "hr.come_back")]);
    s.dialog(
        DialogView::new("hr.leave", "퇴사 처리", MODEL)
            .note("이 사람의 계정이 있으면 바로 막힙니다. 다른 회사에도 재직 중이면 이 회사만 볼 수 없게 됩니다. 만든 문서와 이력은 그대로 남습니다.")
            .param(
                Param::date("date", "퇴사일")
                    .default_with(this_day)
                    .required()
                    .help("오늘까지의 날짜입니다."),
            )
            .run("leave", "퇴사 처리"),
    );
    s.dialog(
        DialogView::new("hr.come_back", "다시 재직으로", MODEL)
            .note("잘못 처리한 퇴사를 되돌리거나, 다시 입사한 사람을 받습니다.")
            .param(
                Param::date("hired_on", "입사일")
                    .help("다시 입사했으면 새 입사일을 적으십시오. 비우면 전의 날짜 그대로입니다."),
            )
            .run("come_back", "재직으로 바꾸기"),
    );
}

fn accounts(s: &mut Screens) {
    asks(
        s,
        &[
            ("give_account", "hr.give_account"),
            ("link_account", "hr.link_account"),
            ("open_account", "hr.open_account"),
        ],
    );
    s.dialog(
        DialogView::new("hr.give_account", "계정 만들기", MODEL)
            .note("첫 비밀번호를 이 사람에게 직접 알려 주십시오.")
            .param(Param::text("login", "로그인").required())
            .param(Param::new_password("password", "첫 비밀번호"))
            .run("give_account", "만들기"),
    );
    s.dialog(
        DialogView::new("hr.link_account", "있는 계정 잇기", MODEL)
            .note("이 사람이 쓰는 계정인지 꼭 확인하십시오. 퇴사로 바꾸면 이 계정이 막힙니다.")
            .param(
                Param::record("user", "계정", user::MODEL)
                    .limit_to(field("login").ne(user::SYSTEM_LOGIN))
                    .required(),
            )
            .run("link_account", "잇기"),
    );
    s.dialog(
        DialogView::new("hr.open_account", "계정 다시 열기", MODEL)
            .note("새 비밀번호를 이 사람에게 직접 알려 주십시오.")
            .param(Param::new_password("password", "새 비밀번호"))
            .run("open_account", "열기"),
    );
}

fn this_day(tx: &mut Tx) -> Res<Input> {
    Ok(tx.today().into())
}
