//! A chance to sell something. Without a partner it is still an inquiry.

mod convert;
mod fill;
mod merge;
mod next;
mod owner;
mod rules;
mod screens;
mod state;

pub(crate) use screens::{INQUIRIES, STEPS, screens};
pub use state::{lose, reopen, win};

use crate::{ALL, MANAGER, OWN, lost_reason, own_or_nobodys, sellers, stage, tag, team};
use app_base::partner;
use mbase::Res;
use mkernel::*;

pub const MODEL: &str = "crm.lead";
/// The state of `mcalc::ledger::Document::Lead`, as it is stored.
pub(crate) const OPEN: &str = "open";
pub(crate) const WON: &str = "won";
pub(crate) const LOST: &str = "lost";
/// A chance without a next action on which nothing has happened for so many days has stopped.
pub const STALLED_AFTER: i32 = 14;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.sequence(Sequence::new(MODEL, "기회", "O{yy}{month}-"));
    b.model(MODEL, "기회")
        .search_by(&[
            "name",
            "code",
            "partner_id.label",
            "company_name",
            "contact_name",
            "email",
            "phone",
        ])
        .order("id desc")
        .logged()
        .private_names()
        .permit(OWN, "cru", own_or_nobodys())
        .permit(ALL, "cru", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies())
        .done()?;
    what_and_how_far(b)?;
    with_whom(b)?;
    by_whom(b)?;
    what_next(b)?;
    actions(b)
}

fn what_and_how_far(b: &mut Builder) -> Res<()> {
    let states = [(OPEN, "진행 중"), (WON, "수주"), (LOST, "실주")];
    let kinds = [("inquiry", "문의"), ("chance", "기회")];
    b.extend(MODEL)
        .field("name", text("제목").required().tracked())
        .field("code", text("번호").readonly().no_copy().numbered(MODEL))
        .field(
            "kind",
            choice("구분", &kinds)
                .compute(fill::kind, &["partner_id"])
                .stored(),
        )
        .field(
            "state",
            choice("상태", &states)
                .default(OPEN)
                .required()
                .readonly()
                .no_copy()
                .tracked()
                .indexed(),
        )
        .field(
            "stage_id",
            many2one("단계", stage::MODEL)
                .required()
                .no_copy()
                .default_with(rules::first_stage)
                .limit_to(open_stage())
                .tracked(),
        )
        .field(
            "column_id",
            many2one("진행", stage::MODEL)
                .compute(fill::column, &["state", "stage_id"])
                .stored()
                .limit_to(open_stage().or(field("result").eq(this("state")))),
        )
        .field(
            "probability",
            integer("성공 확률(%)")
                .compute(fill::probability, &["state", "stage_id"])
                .reads(&["stage_id.probability"])
                .stored()
                .editable()
                .no_copy()
                .tracked()
                .help("단계의 확률을 따릅니다. 이 기회에 맞게 고칠 수 있습니다."),
        )
        .field(
            "expected_revenue",
            money("예상 매출", "currency_id").tracked(),
        )
        .field(
            "weighted",
            money("확률 반영 매출", "currency_id")
                .compute(
                    fill::weighted,
                    &[
                        "expected_revenue",
                        "probability",
                        "company_id.currency_id.rounding",
                    ],
                )
                .stored(),
        )
        .field("date", date("접수일").required().default(today()).no_copy())
        .field("close_date", date("수주 예정일").no_copy().tracked())
        .field("closed_on", date("끝난 날").readonly().no_copy())
        .field(
            "lost_reason_id",
            many2one("실주 사유", lost_reason::MODEL)
                .on_delete_restrict()
                .readonly()
                .no_copy()
                .tracked(),
        )
        .field("tag_ids", many2many("태그", tag::MODEL))
        .field("is_important", boolean("중요"))
        .field("note", multiline("메모"))
        .field(
            "stage_since",
            date("단계에 들어온 날")
                .readonly()
                .no_copy()
                .default(today()),
        )
        .field(
            "active_on",
            date("마지막 움직임").readonly().no_copy().default(today()),
        )
        .field(
            "merged_into_id",
            many2one("합친 기회", MODEL).readonly().no_copy(),
        )
        .constraint(
            &["probability", "expected_revenue", "state"],
            rules::check_numbers,
        )
        .on_change(&["state", "stage_id"], rules::note_stage)
        .done()
}

fn with_whom(b: &mut Builder) -> Res<()> {
    let contact = [
        "partner_id.name",
        "partner_id.type",
        "partner_id.email",
        "partner_id.phone",
        "partner_id.mobile",
        "partner_id.commercial_id.name",
        "partner_id.commercial_id.type",
    ];
    let typed = |label: &str| text(label).stored().editable();
    b.extend(MODEL)
        .field(
            "partner_id",
            many2one("거래처", partner::MODEL)
                .limit_to(convert::linkable())
                .check_company()
                .tracked()
                .indexed()
                .help("비워 두면 문의로 남습니다."),
        )
        .field(
            "commercial_id",
            many2one("대표 거래처", partner::MODEL)
                .compute(fill::commercial, &["partner_id.commercial_id"])
                .stored()
                .indexed(),
        )
        .field("company_name", typed("회사 이름"))
        .field("contact_name", typed("고객 담당자"))
        .field("email", typed("이메일"))
        .field("phone", typed("전화"))
        .field(
            "who",
            text("거래처").compute(
                fill::who,
                &["commercial_id.label", "company_name", "contact_name"],
            ),
        )
        .field(
            "contact_from_id",
            many2one("연락처를 가져온 거래처", partner::MODEL).stored(),
        )
        .compute_reading(
            &[
                "company_name",
                "contact_name",
                "email",
                "phone",
                "contact_from_id",
            ],
            fill::contact,
            &["partner_id"],
            &contact,
        )
        .onchange(&["partner_id"], fill::keep_contact)
        .constraint(&["state", "partner_id"], rules::check_partner)
        .done()
}

fn by_whom(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .field(
            "company_id",
            many2one("회사", "res.company")
                .required()
                .default(my_company()),
        )
        .field("currency_id", related("통화", "company_id.currency_id"))
        .field(
            "user_id",
            many2one("담당자", "res.users")
                .default(me())
                .limit_to(sellers())
                .tracked()
                .indexed()
                .help("다른 사람에게 넘길 때는 '담당자 바꾸기'를 씁니다."),
        )
        .field(
            "team_id",
            many2one("영업팀", team::MODEL)
                .compute(fill::team, &["user_id", "company_id"])
                .reads(team::READS)
                .stored()
                .editable()
                .on_delete_restrict()
                .check_company(),
        )
        .constraint(&["user_id", "company_id"], rules::check_user)
        .on_create(rules::fit_stage)
        .on_change(&["user_id", "team_id", "state"], rules::fit_stage)
        .done()
}

fn what_next(b: &mut Builder) -> Res<()> {
    let states = [("none", "다음 행동 없음")];
    let next = ["state", "next_action", "next_date"];
    let moves = [
        "state",
        "stage_id",
        "user_id",
        "partner_id",
        "expected_revenue",
        "close_date",
        "next_action",
        "next_date",
    ];
    b.extend(MODEL)
        .field("next_action", text("다음 행동").no_copy())
        .field("next_date", date("할 날").no_copy().indexed())
        .field("next_state", choice("빠진 것", &states))
        .field("next_step", text("다음 행동"))
        .field("next_text", text("다음 행동과 날"))
        .compute(&["next_state", "next_step", "next_text"], fill::next, &next)
        .constraint(&["next_action", "next_date"], rules::check_next)
        .on_change(&moves, rules::note_movement)
        .done()?;
    b.extend("mail.log").on_create(rules::note_post).done()
}

fn actions(b: &mut Builder) -> Res<()> {
    let is_open = field("state").eq(OPEN);
    let has_partner = field("partner_id").is_set();
    let has_next = field("next_date").is_set();
    b.extend(MODEL)
        .action(
            Action::new("convert", "기회로 바꾸기", convert::convert)
                .visible_when(is_open.clone().and(has_partner.clone().negate())),
        )
        .action(
            Action::new("take", "내가 맡기", owner::take)
                .visible_when(is_open.clone().and(field("user_id").is_empty())),
        )
        .action(
            Action::new("finish_step", "행동 마치기", next::finish)
                .visible_when(is_open.clone().and(has_next.clone())),
        )
        .action(
            Action::new("plan_step", "다음 행동 정하기", next::plan)
                .visible_when(is_open.clone().and(has_next.negate())),
        )
        .action(
            Action::new("win", "수주", state::win_action)
                .visible_when(is_open.clone().and(has_partner)),
        )
        .action(Action::new("lose", "실주", state::lose_action).visible_when(is_open.clone()))
        .action(
            Action::new("reopen", "되살리기", state::reopen_action)
                .visible_when(is_open.clone().negate()),
        )
        .action(
            Action::new("assign", "담당자 바꾸기", owner::assign)
                .sudo()
                .visible_when(is_open.clone()),
        )
        .action(Action::new("merge", "합치기", merge::merge).visible_when(is_open))
        .action(Action::new("move", "단계 옮기기", state::move_action))
        .done()
}

/// A stage that a chance of this team can be in.
fn open_stage() -> Domain {
    let theirs = field("team_ids")
        .is_empty()
        .or(field("team_ids").eq(this("team_id")));
    field("result").eq(OPEN).and(theirs)
}
