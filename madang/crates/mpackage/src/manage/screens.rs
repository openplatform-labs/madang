//! The page of the modules. It says who made a module and what it may do in its own words, not in those of the module.

use super::update::{ASKED, PASSED};
use super::*;
use crate::store::{IN_USE, STOPPED};
use mui::*;

const STAGE: &str = "modules";

pub(super) fn admin(s: &mut Screens) {
    s.stage(STAGE, "모듈", StageIcon::Module);
    modules(s);
    stores(s);
    shop::dialogs(s);
}

fn stores(s: &mut Screens) {
    s.list(
        ListView::new(OFFER, "스토어의 모듈")
            .stage(STAGE)
            .groups(&[ADMINS])
            .columns(&["label", "state", "version", "maker"])
            .column(Column::new("summary").hide_narrow())
            .column(Column::new("store_id").hide_narrow())
            .facet_each("state")
            .no_new_button()
            .not_searched()
            .empty("아직 없습니다. '스토어'를 열어 '목록 읽기'를 누르십시오."),
    );
    let tones = [
        (shop::OPEN, Tone::Info),
        (shop::USED, Tone::Good),
        (shop::NEWER, Tone::Warn),
    ];
    s.tones(OFFER, "state", &tones);
    s.form(
        FormView::new(OFFER)
            .no_create()
            .no_copy()
            .no_delete()
            .facts(&["state", "version", "maker", "store_id"])
            .next("fetch")
            .hide("take_file")
            .warning(
                Tone::Warn,
                "스토어가 말하는 것입니다. 받은 다음에 마당이 파일에서 직접 읽어 다시 보여 줍니다.",
                field("state").eq(shop::OPEN),
            )
            .section(
                Section::new("why", "알릴 것")
                    .when(field("why").is_set())
                    .item(Item::new("why").wide()),
            )
            .section(
                Section::new("main", "모듈")
                    .item(Item::new("summary").wide())
                    .item(Item::new("needs").wide().when(field("needs").is_set()))
                    .item(Item::new("permissions").wide())
                    .item(Item::new("versions").wide())
                    .item(Item::new("sha256").wide()),
            ),
    );
    s.list(
        ListView::new(STORE, "스토어")
            .stage(STAGE)
            .groups(&[ADMINS])
            .columns(&["repo", "title", "revision", "read_at"])
            .new_button("스토어 더하기")
            .not_searched()
            .empty("스토어가 없습니다."),
    );
    s.form(
        FormView::new(STORE)
            .no_copy()
            .next("read")
            .hide("take_list")
            .warning(
                Tone::Info,
                "아직 목록을 읽지 않았습니다. '목록 읽기'를 누르면 이 브라우저가 GitHub에서 받아 마당에 넘깁니다.",
                field("read_at").is_empty(),
            )
            .section(
                Section::new("main", "스토어")
                    .item(Item::new("repo").wide())
                    .fields(&["title", "revision", "read_at"]),
            ),
    );
    s.button(STORE, "read", Button::new().icon(Icon::Refresh));
}

fn modules(s: &mut Screens) {
    let tones = [
        (WAITING, Tone::Warn),
        (UPDATE, Tone::Info),
        (IN_USE, Tone::Good),
        (STOPPED, Tone::Bad),
    ];
    s.tones(MODEL, "state", &tones);
    s.tones(MODEL, "wish", &[(REMOVE, Tone::Bad), (INSTALL, Tone::Info)]);
    s.list(
        ListView::new(MODEL, "모듈")
            .stage(STAGE)
            .groups(&[ADMINS])
            .columns(&["label", "state", "wish", "version", "maker"])
            .column(Column::new("summary").hide_narrow())
            .facet(Facet::new("in_use", "사용 중", field("state").eq(IN_USE)))
            .facet(Facet::new("stopped", "중지", field("state").eq(STOPPED)))
            .facet(Facet::new(
                "waiting",
                "허락 필요",
                field("state").is_in(keys(&[WAITING, UPDATE])),
            ))
            .facet(Facet::new(
                "builtin",
                "기본 모듈",
                field("state").eq(BUILTIN),
            ))
            .facet(Facet::new(
                "wish",
                "다시 시작하면 적용",
                field("wish").is_set(),
            ))
            .new_button("모듈 올리기")
            .not_searched()
            .empty("모듈이 없습니다."),
    );
    let form = FormView::new(MODEL)
        .no_copy()
        .no_delete()
        .facts(&["state", "version", "maker"])
        .next("restart")
        .next("install")
        .next("exchange")
        .next("look")
        .hide_when("look", field("test").ne(ASKED))
        .next("start")
        .next("stop")
        .warning_with(
            Tone::Info,
            "아직 적용되지 않았습니다. 마당을 다시 시작하면 적용됩니다.",
            field("wish").is_set(),
            "restart",
        )
        .warning(
            Tone::Info,
            "자료의 복사본에서 새 버전을 열어 보는 중입니다. 업무는 계속됩니다. 잠시 뒤에 '결과 보기'를 누르십시오.",
            field("test").eq(ASKED),
        )
        .warning(
            Tone::Warn,
            "바꿀 수 있습니다. 무엇이 달라지는지 아래에서 보고 허락하십시오. 누가 만들었는지는 마당이 확인하지 못했습니다.",
            field("test").eq(PASSED).and(field("wish").is_empty()),
        )
        .warning(
            Tone::Bad,
            "하지 못했습니다. 아래에 까닭이 있습니다. 모듈은 전과 같습니다.",
            field("trouble").is_set(),
        )
        .warning(
            Tone::Warn,
            "누가 만들었는지 마당이 확인하지 못했습니다. 허락하면 아래의 권한으로 재고와 장부를 바꿀 수 있습니다.",
            field("state").eq(WAITING),
        )
        .warning(
            Tone::Info,
            "중지한 모듈입니다. 있던 문서는 읽을 수 있고, 그 문서를 지키는 규칙은 계속 돕니다.",
            field("state").eq(STOPPED),
        );
    let form = form
        .section(
            Section::new("file", "올릴 파일")
                .when(field("name").is_empty())
                .item(Item::new("text").input(InputKind::File).wide()),
        )
        .section(
            Section::new("trouble", "하지 못한 까닭")
                .when(field("trouble").is_set())
                .item(Item::new("trouble").wide()),
        )
        .section(
            Section::new("main", "모듈")
                .when(field("name").is_set())
                .item(Item::new("summary").wide())
                .fields(&["wish", "name", "maker", "version"])
                .item(Item::new("was").when(field("was").is_set()))
                .item(Item::new("test").when(field("test").is_set())),
        )
        .section(
            Section::new("changes", "달라지는 것")
                .note("권한과 규칙은 두 파일을 견준 것이고, 자료의 건수는 복사본에서 열어 보고 센 것입니다.")
                .when(field("test").eq(PASSED))
                .item(Item::new("gains").wide())
                .item(Item::new("terms").wide())
                .item(Item::new("rules").wide())
                .item(Item::new("effects").wide())
                .item(Item::new("by_hand").wide())
                .item(Item::new("losses").wide()),
        )
        .section(
            Section::new("others", "함께 설치하는 모듈")
                .note("이 모듈이 기대는 것이거나 함께 받은 것입니다. 한 번에 허락하고 한 번에 설치합니다.")
                .when(field("others").is_set())
                .item(Item::new("others").wide()),
        )
        .section(
            Section::new("permissions", "필요한 권한")
                .note("마당이 파일의 머리에서 읽은 것입니다. 여기에 없는 것은 하지 못합니다.")
                .when(field("permissions").is_set())
                .item(Item::new("permissions").wide()),
        )
        .section(
            Section::new("about", "제작자의 소개")
                .when(field("about").is_set())
                .item(Item::new("about").page()),
        )
        .section(
            Section::new("files", "들어 있는 파일")
                .note("여러 파일로 만든 모듈입니다. 적힌 차례대로 읽습니다.")
                .when(field("files").is_set())
                .item(Item::new("files").wide()),
        )
        .section(
            Section::new("proof", "파일")
                .when(field("sha256").is_set())
                .item(Item::new("sha256").wide())
                .item(Item::new("store").when(field("store").is_set()))
                .fields(&["allowed_by", "allowed_at"]),
        );
    s.form(form);
    s.button(MODEL, "restart", Button::new().icon(Icon::Refresh));
    s.button(MODEL, "install", Button::new().icon(Icon::Check));
    s.button(MODEL, "exchange", Button::new().icon(Icon::Check));
    s.button(MODEL, "look", Button::new().icon(Icon::Refresh));
    s.button(MODEL, "remove", Button::new().icon(Icon::Trash).danger());
    s.stat(
        Stat::computed("modules.wishes", "적용할 모듈", wishes)
            .stage(STAGE)
            .groups(&[ADMINS])
            .first(),
    );
}

fn wishes(tx: &mut Tx) -> Res<Option<StatValue>> {
    let count = tx.count(MODEL, field("wish").is_set())?;
    Ok((count > 0).then(|| StatValue {
        text: format!("{count}개"),
        note: "마당을 다시 시작하면 적용됩니다.".to_string(),
        tone: Tone::Warn,
        location: format!("list/{MODEL}?facets=wish"),
        ..StatValue::default()
    }))
}
