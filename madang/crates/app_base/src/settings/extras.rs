//! What a company adds to its documents without a program. See `mkernel::Builder::take_extras`.

use crate::SYSTEM;
use crate::rail::COMPANY;
use mbase::{Dec, Res};
use mkernel::{Tx, Vals, field, vals};
use mui::*;

const MODEL: &str = "ir.extra";

pub(super) fn admin(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "더한 항목")
            .stage(COMPANY)
            .groups(&[SYSTEM])
            .columns(&[
                "name",
                "model",
                "kind",
                "company_id",
                "in_list",
                "is_hidden",
                "kept",
            ])
            .facet(Facet::new("hidden", "숨긴 것", field("is_hidden").eq(true)))
            .group_by(&["model", "company_id"])
            .new_button("새 항목")
            .empty(
                "더한 항목이 없습니다. 모듈이 허락한 문서에 회사마다 20개까지 더할 수 있습니다.",
            ),
    );
    s.form(
        FormView::new(MODEL)
            .section(
                Section::new("main", "더한 항목")
                    .note("그 문서를 볼 수 있는 사람은 모두 이 항목의 값도 봅니다. 비밀을 적는 항목은 만들지 마십시오. 숫자 항목에 금액을 적을 수는 있지만 어떤 합계, 예산, 청구에도 들어가지 않습니다.")
                    .fields(&["name", "model", "kind", "company_id", "in_list", "sequence"]),
            )
            .section(
                Section::new("state", "적힌 값")
                    .note("지우려면 먼저 숨기십시오. 숨긴 항목은 값이 남아 있어 되살릴 수 있습니다.")
                    .fields(&["is_hidden", "kept"]),
            )
            .lines(
                Lines::new("option_ids", "선택지")
                    .columns(&["name"])
                    .sequence("sequence")
                    .when(field("kind").eq("choice")),
            )
            .no_copy(),
    );
    s.button(MODEL, "erase", Button::new().danger());
    s.dialog(
        DialogView::new("extra.erase", "항목과 값을 완전히 지웁니다", MODEL)
            .note("모든 문서에서 이 항목에 적힌 값이 함께 사라지고, 되살릴 수 없습니다. 예전 백업에는 남아 있습니다.")
            .param(Param::number("values", "함께 사라지는 값 (건)", 0).readonly())
            .prefill(count)
            .run("erase", "완전히 지우기"),
    );
}

fn count(_: &mut Tx, _: &[i64], args: &Vals) -> Res<Vals> {
    Ok(vals! { "values" => Dec::from_int(args.int("count")?)? })
}
