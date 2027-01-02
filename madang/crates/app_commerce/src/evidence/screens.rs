//! What we see of the evidence: the list, what one says, what doesn't fit, and whether a company keeps any.

use super::trouble::is_there;
use super::{MODEL, sign, trouble, watch};
use crate::key;
use app_account::entry;
use app_crm::{MANAGER, OWN};
use app_sale::order;
use mkernel::field;
use mui::*;

/// The stages of `app_sale` and of what its managers set.
const SALE: &str = "sale";
const SETUP: &str = "sales.setup";

pub(crate) fn screens(s: &mut Screens) {
    evidence(s);
    troubles(s);
    settings(s);
    for model in [order::MODEL, entry::MODEL] {
        let path = if model == order::MODEL {
            "order_id"
        } else {
            "entry_id"
        };
        s.change_form(model, |form| {
            form.warning(
                Tone::Bad,
                "이 문서가 증거와 다릅니다. '증거와 다른 것'에서 무엇이 다른지 보십시오.",
                field("trouble_ids").any(is_there()),
            )
            .related(Related::new("evidence", "거래 증거", MODEL, path))
            .related(
                Related::new("trouble", "증거와 다른 것", trouble::MODEL, path).when(is_there()),
            )
        });
    }
}

fn evidence(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "거래 증거")
            .stage(SALE)
            .groups(&[OWN])
            .columns(&[
                "no",
                "kind",
                "number",
                "customer_id",
                "edition",
                "agreement",
            ])
            .column(Column::new("reason").hide_narrow())
            .column(Column::new("made").hide_narrow())
            .facet(Facet::new(
                "latest",
                "지금의 판만",
                field("is_latest").eq(true),
            ))
            .group_by(&["kind", "customer_id"])
            .empty(
                "증거가 없습니다. '증거 남기기'에서 시작하면 확정하는 주문과 청구서마다 생깁니다.",
            ),
    );
    s.form(
        FormView::new(MODEL)
            .no_create()
            .no_copy()
            .no_delete()
            .kind("kind")
            .facts(&["no", "edition", "made", "agreement"])
            .section(
                Section::new("main", "거래 증거")
                    .note(
                        "그때 정한 내용입니다. 문서가 바뀌면 이것은 그대로 남고 새 판이 생깁니다.",
                    )
                    .fields(&[
                        "customer_id",
                        "reason",
                        "order_id",
                        "transfer_id",
                        "entry_id",
                        "key_id",
                    ]),
            )
            .section(
                Section::new("text", "적힌 그대로")
                    .item(Item::new("hash").wide())
                    .item(Item::new("text").wide()),
            )
            .lines(
                Lines::new("signature_ids", "서명")
                    .readonly()
                    .columns(&["owner", "way", "state", "member_id", "key_id", "made"])
                    .empty("아직 서명이 없습니다."),
            ),
    );
    s.form(
        FormView::new(sign::MODEL)
            .no_create()
            .no_copy()
            .no_delete()
            .section(Section::new("main", "서명").fields(&[
                "evidence_id",
                "owner",
                "way",
                "state",
                "member_id",
                "key_id",
                "made",
            ])),
    );
}

fn troubles(s: &mut Screens) {
    s.list(
        ListView::new(trouble::MODEL, "증거와 다른 것")
            .stage(SALE)
            .groups(&[MANAGER])
            .columns(&["what", "about", "detail", "state"])
            .facet(Facet::new("open", "살펴볼 것", field("state").eq("open")))
            .selected(&["open"])
            .group_by(&["what"])
            .empty("모두 맞습니다."),
    );
    s.form(
        FormView::new(trouble::MODEL)
            .no_create()
            .no_copy()
            .no_delete()
            .kind("what")
            .facts(&["state", "found", "ended"])
            .next("know")
            .section(
                Section::new("main", "증거와 다른 것")
                    .note("문서나 증거가 마당을 거치지 않고 바뀐 것입니다. 여기서 고쳐지는 것은 없습니다. 까닭을 찾아 바로잡으면 저절로 닫힙니다.")
                    .item(Item::new("detail").wide())
                    .fields(&["evidence_id", "order_id", "entry_id", "transfer_id"]),
            ),
    );
}

fn settings(s: &mut Screens) {
    s.list(
        ListView::new(watch::MODEL, "증거 남기기")
            .stage(SETUP)
            .groups(&[MANAGER])
            .columns(&["company_id", "since", "person_id"])
            .column(Column::new("checked").hide_narrow())
            .column(Column::new("compared").hide_narrow())
            .new_button("회사 더하기")
            .empty("아직 증거를 남기는 회사가 없습니다. 거래한 내용이 나중에 바뀌지 않았음을 보여야 할 때 시작하십시오."),
    );
    s.form(
        FormView::new(watch::MODEL)
            .no_copy()
            .facts(&["since", "checked", "compared"])
            .next("start")
            .warning(
                Tone::Warn,
                "해시를 따로 적어 두는 프로그램이 아직 맞춰 보지 않았습니다. 그 프로그램이 없으면 누가 증거까지 모두 다시 만든 것은 고객의 파일로만 알 수 있습니다.",
                field("since").is_set().and(field("compared").is_empty()),
            )
            .section(
                Section::new("main", "증거 남기기")
                    .note("확정한 주문과 청구서의 내용을 그대로 적고, 앞의 것과 해시로 잇습니다.")
                    .fields(&["company_id", "person_id"]),
            )
            .section(
                Section::new("result", "마지막으로 견준 결과")
                    .when(field("checked").is_set())
                    .item(Item::new("result").wide())
                    .fields(&["compared_no"]),
            ),
    );
    s.list(
        ListView::new(key::MODEL, "서명 열쇠")
            .stage(SETUP)
            .groups(&[MANAGER])
            .columns(&["owner", "member_id", "print", "state"])
            .column(Column::new("made").hide_narrow())
            .facet(Facet::new("used", "쓰는 것", field("state").eq("used")))
            .selected(&["used"])
            .empty("등록한 열쇠가 없습니다. 고객은 사이트의 '내 계정'에서, 우리 것은 증거 프로그램이 등록합니다."),
    );
    s.form(
        FormView::new(key::MODEL)
            .no_create()
            .no_copy()
            .no_delete()
            .facts(&["state", "made"])
            .section(
                Section::new("main", "서명 열쇠")
                    .note("공개 열쇠입니다. 서명하는 열쇠는 고객의 기기나 증거 프로그램에만 있습니다.")
                    .fields(&["owner", "member_id", "algorithm", "place"])
                    .item(Item::new("print").wide()),
            ),
    );
}
