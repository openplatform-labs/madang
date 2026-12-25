use super::{MODEL, OPEN};
use crate::lead::state::LOSE_DIALOG;
use crate::lead::{convert, merge, next};
use crate::{lost_reason, sellers};
use app_base::partner;
use mkernel::field;
use mui::*;

pub(super) fn screens(s: &mut Screens) {
    s.button(
        MODEL,
        "convert",
        Button::new().icon(Icon::Link).asks("crm.convert"),
    );
    s.button(MODEL, "finish_step", Button::new().asks("crm.finish"));
    s.button(MODEL, "plan_step", Button::new().asks("crm.plan"));
    s.button(MODEL, "lose", Button::new().danger().asks(LOSE_DIALOG));
    s.button(MODEL, "assign", Button::new().asks("crm.assign"));
    s.button(MODEL, "merge", Button::new().asks("crm.merge"));
    s.button(MODEL, "win", Button::new().icon(Icon::Check));

    let next_action = || Param::text("next_action", "다음 행동").placeholder("전화하기");
    let next_date = || Param::date("next_date", "할 날");
    s.dialog(
        DialogView::new("crm.finish", "행동을 마치고 다음을 정합니다", MODEL)
            .param(Param::text("done", "한 일").required())
            .param(Param::multiline("memo", "결과").placeholder("나눈 이야기, 정한 것"))
            .param(next_action().help("비워 두면 다음 행동 없이 남습니다."))
            .param(next_date())
            .prefill(next::planned)
            .run("finish_step", "마치기"),
    );
    s.dialog(
        DialogView::new("crm.plan", "다음 행동을 정합니다", MODEL)
            .param(next_action().required())
            .param(next_date().required())
            .run("plan_step", "정하기"),
    );
    s.dialog(
        DialogView::new(LOSE_DIALOG, "실주로 닫습니다", MODEL)
            .note("왜 놓쳤는지 남겨 두면 다음에 도움이 됩니다. 나중에 되살릴 수 있습니다.")
            .param(Param::record("reason", "실주 사유", lost_reason::MODEL).required())
            .param(Param::multiline("note", "덧붙일 말"))
            .run("lose", "실주로 닫기"),
    );
    s.dialog(
        DialogView::new("crm.convert", "문의를 기회로 바꿉니다", MODEL)
            .param(
                Param::record("partner", "거래처", partner::MODEL)
                    .limit_to(convert::linkable())
                    .help("비워 두면 아래 내용으로 새 거래처를 만듭니다."),
            )
            .param(Param::text("company_name", "회사 이름"))
            .param(Param::text("contact_name", "고객 담당자"))
            .param(Param::text("phone", "전화"))
            .param(Param::text("email", "이메일"))
            .prefill(convert::known)
            .run("convert", "기회로 바꾸기"),
    );
    s.dialog(
        DialogView::new("crm.assign", "담당자를 바꿉니다", MODEL)
            .param(
                Param::record("user", "새 담당자", "res.users")
                    .limit_to(sellers())
                    .required(),
            )
            .param(Param::multiline("note", "전할 말"))
            .run("assign", "넘기기"),
    );
    let open = field("state").eq(OPEN);
    s.dialog(
        DialogView::new("crm.merge", "같은 기회를 하나로 합칩니다", MODEL)
            .note("남길 기회의 빈칸을 나머지에서 채우고, 태그와 메모를 모은 뒤 나머지는 지웁니다.")
            .param(
                Param::record("stays", "남길 기회", MODEL)
                    .limit_to(open.clone())
                    .required(),
            )
            .param(
                Param::records("others", "합칠 기회", MODEL)
                    .limit_to(open)
                    .required(),
            )
            .prefill(merge::chosen)
            .run("merge", "합치기"),
    );
}
