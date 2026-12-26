use super::items::held;
use super::run::waiting;
use super::{ITEM, MODEL, RUN, token};
use crate::{PEOPLE, employee};
use app_base::{SYSTEM, user};
use mbase::Res;
use mkernel::*;
use mui::*;

const HELD: &str = "hr.sync.held";
/// A synchronization comes every few minutes. After so many seconds something is wrong.
const LATE: i64 = 24 * 60 * 60;

/// In the office a synchronization only shows on those who come from it.
pub(crate) fn screens(s: &mut Screens) {
    s.change_form(employee::MODEL, |form| {
        comes_from_ad(form)
            .hide_when("leave", field("is_linked").eq(true))
            .hide_when("come_back", field("is_linked").eq(true))
    });
}

fn comes_from_ad(form: FormView) -> FormView {
    form.warning(
        Tone::Info,
        "AD와 이어진 사원입니다. AD에서 온 값과 재직은 AD에서 바꿉니다.",
        field("is_linked").eq(true),
    )
}

pub(crate) fn admin(s: &mut Screens) {
    s.tones(
        RUN,
        "state",
        &[
            ("receiving", Tone::Info),
            ("waiting", Tone::Warn),
            ("applied", Tone::Good),
        ],
    );
    s.tones(
        ITEM,
        "act",
        &[
            ("new", Tone::Good),
            ("hold", Tone::Warn),
            ("leave", Tone::Bad),
        ],
    );
    directory(s);
    token(s);
    run(s);
    items(s);
    others(s);
    home(s);
}

fn directory(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "사원 동기화")
            .stage(PEOPLE)
            .groups(&[SYSTEM])
            .columns(&["name", "kind", "last_success"])
            .new_button("새 연결")
            .empty("AD나 LDAP의 사원을 받으려면 연결을 만드십시오. 그다음 토큰을 만들어 연결 프로그램에 줍니다."),
    );
    s.form(
        FormView::new(MODEL)
            .no_copy()
            .facts(&["last_success"])
            .hide_when("new_token", field("token_made").is_empty()) // the warning has the button
            .hide("keep_token")
            .warning_with(
                Tone::Info,
                "토큰이 없어 연결 프로그램이 아직 사원을 보낼 수 없습니다.",
                field("token_made").is_empty(),
                "new_token",
            )
            .section(
                Section::new("main", "연결")
                    .note("AD를 읽는 것은 따로 도는 연결 프로그램입니다. 토큰으로 이 연결에만 사원을 보냅니다. 여기서는 받은 것을 어떻게 다룰지 정합니다.")
                    .fields(&["name", "kind", "company_id"])
                    .item(Item::new("account_group").wide())
                    .fields(&["last_success", "token_made"]),
            )
            .section(
                Section::new("safety", "안전 한도")
                    .note("이보다 많은 사람이 퇴사하거나 계정이나 권한을 잃게 되면 적용하지 않고 승인을 기다립니다.")
                    .item(Item::new("least").suffix("명"))
                    .item(Item::new("percent").suffix("%")),
            )
            .lines(
                Lines::new("right_ids", "권한 대응표")
                    .columns(&["name", "key", "group_id"])
                    .empty("AD 그룹으로 주는 권한이 없습니다. 권한은 사용자 화면에서 줍니다."),
            ),
    );
}

/// The only time that a token is seen.
fn token(s: &mut Screens) {
    s.button(MODEL, "new_token", Button::new().icon(Icon::Lock));
    s.button(MODEL, "drop_token", Button::new().danger());
    s.dialog(
        DialogView::new(token::DIALOG, "새 토큰", MODEL)
            .note("지금 한 번만 보입니다. 모두 복사해서 연결 프로그램의 토큰 파일에 넣으십시오. 잃어버리면 새로 만듭니다.")
            .param(Param::multiline("token", "토큰"))
            .run("keep_token", "적어 두었습니다"),
    );
}

fn run(s: &mut Screens) {
    s.list(
        ListView::new(RUN, "동기화 기록")
            .stage(PEOPLE)
            .groups(&[SYSTEM])
            .columns(&[
                "started",
                "directory_id",
                "state",
                "made",
                "changed",
                "gone",
            ])
            .column(Column::new("back").hide_narrow())
            .column(Column::new("held").hide_narrow())
            .facet_each("state")
            .todo("state:waiting")
            .no_new_button()
            .not_searched()
            .empty("바뀐 것이 있던 동기화가 여기에 남습니다."),
    );
    s.form(
        FormView::new(RUN)
            .no_create()
            .no_copy()
            .no_delete()
            .kind("state")
            .facts(&["directory_id", "people"])
            .next("approve")
            .next("show_items")
            .warning(
                Tone::Warn,
                "저절로 적용하지 않고 멈췄습니다. 아래의 까닭과 사람마다 할 일을 확인하십시오.",
                waiting().and(field("may_approve").eq(true)),
            )
            .warning(
                Tone::Bad,
                "이대로는 적용할 수 없습니다. 까닭을 바로잡으면 다음 동기화가 새로 계획합니다.",
                waiting().and(field("may_approve").eq(false)),
            )
            .section(
                Section::new("why", "멈춘 까닭")
                    .when(field("reason").is_set())
                    .item(Item::new("reason").wide()),
            )
            .section(
                Section::new("main", "결과")
                    .fields(&[
                        "directory_id",
                        "people",
                        "made",
                        "changed",
                        "gone",
                        "back",
                        "held",
                    ])
                    .fields(&["finished", "user_id"]),
            ),
    );
    s.button(RUN, "approve", Button::new().icon(Icon::Check));
    s.button(RUN, "drop", Button::new().danger());
}

fn items(s: &mut Screens) {
    // The first one is what a run opens, so it leaves nobody out.
    s.list(
        ListView::new(ITEM, "사람마다 할 일")
            .groups(&[SYSTEM])
            .columns(&["name", "act", "changes", "reason"])
            .facet_each("act")
            .bulk("link")
            .no_new_button()
            .not_searched()
            .empty("할 일이 없습니다."),
    );
    s.list(
        ListView::new(ITEM, "정할 사람")
            .named(HELD)
            .stage(PEOPLE)
            .groups(&[SYSTEM])
            .only(held())
            .columns(&["name", "login", "reason"])
            .column(Column::new("match_id").hide_narrow())
            .column(Column::new("account_id").hide_narrow())
            .facet(Facet::new(
                "may_link",
                "이을 수 있음",
                field("may_link").eq(true),
            ))
            .bulk("link")
            .no_new_button()
            .not_searched()
            .empty("정할 것이 없습니다."),
    );
    s.form(
        FormView::new(ITEM)
            .no_create()
            .no_copy()
            .no_delete()
            .facts(&["act", "login"])
            .next("link")
            .section(
                Section::new("main", "할 일")
                    .item(Item::new("changes").wide())
                    .item(Item::new("reason").wide())
                    .fields(&[
                        "match_id",
                        "account_id",
                        "employee_id",
                        "company_id",
                        "run_id",
                    ]),
            )
            .section(Section::new("directory", "AD").fields(&["login", "key"])),
    );
}

/// What the synchronization adds to the screens of employees and users.
fn others(s: &mut Screens) {
    s.change_list(employee::MODEL, |list| {
        list.facet(Facet::new(
            "no_password",
            "비밀번호를 정할 사람",
            no_password(),
        ))
    });
    s.change_form(employee::MODEL, comes_from_ad);
    s.change_form(user::MODEL, |form| {
        form.change_section("rights", |section| {
            section
                .item(Item::new("directory_group_ids").wide())
                .item(Item::new("closed_by_sync").when(field("active").eq(false)))
        })
    });
}

/// Those whom a synchronization has given an account that they can't use yet.
fn no_password() -> Domain {
    employee::working()
        .and(field("is_linked").eq(true))
        .and(field("user_id.active").eq(true))
        .and(field("user_id.has_password").ne(true))
}

fn home(s: &mut Screens) {
    s.stat(
        Stat::computed("hr.sync_waiting", "승인할 동기화", count_waiting)
            .stage(PEOPLE)
            .groups(&[SYSTEM])
            .first(),
    );
    s.stat(
        Stat::computed("hr.sync_held", "동기화에서 정할 사람", count_held)
            .stage(PEOPLE)
            .groups(&[SYSTEM]),
    );
    s.stat(
        Stat::computed("hr.no_password", "비밀번호를 정할 사람", count_no_password)
            .stage(PEOPLE)
            .groups(&[SYSTEM]),
    );
    s.stat(
        Stat::computed("hr.sync_late", "오래된 동기화", late)
            .stage(PEOPLE)
            .groups(&[SYSTEM]),
    );
}

fn count_waiting(tx: &mut Tx) -> Res<Option<StatValue>> {
    let count = tx.count(RUN, waiting())?;
    let note = "확인해야 적용됩니다.";
    let list = "list/hr.sync.run?facets=state:waiting";
    Ok(crate::home::some(count, "건", note, list))
}

fn count_held(tx: &mut Tx) -> Res<Option<StatValue>> {
    let count = tx.count(ITEM, held())?;
    let note = "같은 사람인지, 무엇이 겹치는지 보십시오.";
    Ok(crate::home::some(count, "명", note, "list/hr.sync.held"))
}

fn count_no_password(tx: &mut Tx) -> Res<Option<StatValue>> {
    let count = tx.count(employee::MODEL, no_password())?;
    let note = "정해 주기 전에는 로그인할 수 없습니다.";
    let list = "list/hr.employee?facets=no_password";
    Ok(crate::home::some(count, "명", note, list))
}

fn late(tx: &mut Tx) -> Res<Option<StatValue>> {
    let now = tx.now().secs();
    let mut oldest = None;
    for id in tx.search(MODEL, Domain::All)? {
        if let Some(last) = tx.datetime(MODEL, id, "last_success")?
            && now.saturating_sub(last.secs()) > LATE
        {
            oldest = Some(oldest.map_or(last, |old: mbase::DateTime| old.min(last)));
        }
    }
    let Some(oldest) = oldest else {
        return Ok(None);
    };
    let zone = tx.zone();
    Ok(Some(StatValue {
        text: oldest.date_in(zone).to_string(),
        note: "하루 넘게 AD에서 받은 것이 없습니다.".to_string(),
        tone: Tone::Bad,
        location: "list/hr.directory".to_string(),
        ..StatValue::default()
    }))
}
