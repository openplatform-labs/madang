use crate::entry::{MODEL, refund, screens};
use crate::payment::pay as payment;
use crate::{account, journal, this_day};
use mkernel::{Domain, field};
use mui::*;

pub(super) fn pay(s: &mut Screens) {
    s.dialog(
        DialogView::new("account.pay", "수금·지급을 적습니다", MODEL)
            .title_when(screens::brings_money(), "수금을 적습니다")
            .title_when(screens::costs_money(), "지급을 적습니다")
            .note_for_many(
                "거래처마다 한 건씩 적습니다. 거래처가 여럿이면 남은 금액을 모두 적습니다.",
            )
            .param(
                Param::date("date", "날짜")
                    .default_with(this_day)
                    .required(),
            )
            .param(
                Param::record("journal", "은행·현금", journal::MODEL)
                    .limit_to(field("type").is_in(["bank", "cash"]))
                    .default_with(payment::usual_journal),
            )
            .param(
                Param::number("amount", "금액", 4)
                    .help("비우면 지금 주고받을 전액입니다. 기한을 정하지 않은 유보금은 뺍니다."),
            )
            .param(
                Param::number("book_amount", "장부 금액", 4)
                    .when(field("is_foreign").eq(true))
                    .help("통장에서 드나든 회사 통화의 금액입니다. 비우면 그날 환율로 계산합니다."),
            )
            .param(
                Param::choice(
                    "rest",
                    "차액",
                    &[
                        ("open", "미결로 남기기"),
                        ("close", "차액 계정으로 정리하기"),
                    ],
                )
                .default("open")
                .required(),
            )
            .param(
                Param::record("account", "차액 계정", account::MODEL)
                    .only_for("rest", "close")
                    .limit_to(field("group").is_in(["income", "expense"]))
                    .help("비우면 회계 설정의 수수료 계정입니다."),
            )
            .param(Param::text("memo", "적요"))
            .prefill(payment::start)
            .run("pay", "전기하고 맞추기"),
    );
}

pub(super) fn release(s: &mut Screens) {
    s.dialog(
        DialogView::new("account.release", "유보금의 기한을 정합니다", MODEL)
            .note("준공 검사나 하자 기간이 끝나 유보금을 주고받을 날입니다. 그날이 지나면 기한이 지난 돈으로 보입니다.")
            .param(
                Param::date("date", "기한")
                    .default_with(this_day)
                    .required(),
            )
            .run("release", "정하기"),
    );
}

pub(super) fn reverse(s: &mut Screens) {
    s.dialog(
        DialogView::new("account.reverse", "되돌리는 전표를 만듭니다", MODEL)
            .title_when(is_invoice(), "환불을 만듭니다")
            .title_when(is_payment(), "수금·지급을 되돌립니다")
            .note("원래 전표는 그대로 두고, 차변과 대변을 바꾼 새 전표를 만듭니다.")
            .param(
                Param::date("date", "날짜")
                    .default_with(this_day)
                    .required(),
            )
            .param(
                Param::table(
                    "rows",
                    "환불할 품목",
                    vec![
                        Param::text("item", "품목"),
                        Param::number("left", "남은 수량", 4).readonly(),
                        Param::number("quantity", "환불할 수량", 4),
                    ],
                )
                .when(is_invoice()),
            )
            .param(
                Param::choice(
                    "mode",
                    "방법",
                    &[
                        ("now", "만들고 바로 전기하기"),
                        ("draft", "초안만 만들어 고치기"),
                    ],
                )
                .default("now")
                .required()
                .when(field("payment_ids").is_empty()),
            )
            .param(Param::text("reason", "사유").placeholder("반품, 금액 정정"))
            .prefill(refund::start)
            .run("reverse", "만들기"),
    );
}

fn is_invoice() -> Domain {
    field("kind").is_in(["sale_invoice", "purchase_bill"])
}

fn is_payment() -> Domain {
    field("payment_ids").is_set()
}
