use crate::{bill, order};
use app_account::entry;
use mkernel::field;
use mui::*;

pub(super) fn screens(s: &mut Screens) {
    s.dialog(
        DialogView::new("purchase.bill", "공급처 청구서를 적습니다", order::MODEL)
            .note(
                "받은 만큼, 서비스는 주문한 만큼 초안을 만듭니다. 전기하기 전에 고칠 수 있습니다.",
            )
            .param(Param::date("date", "청구일").help("공급처의 청구서에 적힌 날입니다."))
            .param(Param::text("ref", "청구서 번호"))
            .param(
                Param::check("ahead", "아직 받지 않은 것도")
                    .help("물건보다 청구서가 먼저 왔을 때 켜십시오."),
            )
            .param(
                Param::table(
                    "parts",
                    "금액으로 청구받는 품목",
                    vec![
                        Param::text("line", "품목"),
                        Param::number("amount", "이번 금액(세금 제외)", 6),
                    ],
                )
                .when(field("line_ids").any(field("open_amount").ne(0))),
            )
            .prefill(bill::prefill)
            .run("bill", "초안 만들기"),
    );
    s.dialog(
        DialogView::new("purchase.reject", "발주를 반려합니다", order::MODEL)
            .note("발주는 취소되고, 요청한 사람이 사유를 이력에서 봅니다.")
            .param(Param::multiline("reason", "반려하는 사유").required())
            .run("reject", "반려"),
    );
    let columns = vec![
        Param::text("line", "품목"),
        Param::number("quantity", "청구 수량", 4),
        Param::number("amount", "청구 금액(세금 제외)", 6),
    ];
    s.dialog(
        DialogView::new("purchase.take", "발주한 품목을 가져옵니다", entry::MODEL)
            .size(DialogSize::Large)
            .note("지금 청구받을 만큼 채웠습니다. 넣지 않을 줄은 0으로 두십시오. 금액으로 청구받는 품목에는 단가처럼 금액을 적습니다.")
            .param(Param::table("lines", "발주 품목", columns))
            .prefill(bill::take_rows)
            .run("take_orders", "가져오기"),
    );
    s.button(
        entry::MODEL,
        "take_orders",
        Button::new().asks("purchase.take"),
    );
}
