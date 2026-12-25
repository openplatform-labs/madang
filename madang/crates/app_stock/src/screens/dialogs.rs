use crate::{count, entry, location, quant, returns, shift, transfer};
use app_base::product;
use mkernel::field;
use mui::*;

pub(super) fn screens(s: &mut Screens) {
    s.dialog(completing(entry::PLAIN, None));
    s.dialog(completing(entry::LOTS, Some(of_stock())));
    s.dialog(completing(entry::NEW_LOTS, Some(of_new_goods())));
    let back = vec![
        Param::text("product", "상품"),
        Param::number("quantity", "반품 수량", 6),
    ];
    s.dialog(
        DialogView::new("stock.return", "반품할 수량을 적으십시오", transfer::MODEL)
            .note("반품 입출고를 만듭니다. 물건을 받거나 보낸 뒤에 완료하십시오.")
            .param(Param::table("moves", "품목", back))
            .prefill(returns::rows)
            .run("return", "반품 만들기"),
    );
    s.dialog(
        DialogView::new("stock.move", "다른 위치로 옮깁니다", quant::MODEL)
            .param(
                Param::record("target_id", "옮길 위치", location::MODEL)
                    .required()
                    .limit_to(field("kind").eq("internal")),
            )
            .param(Param::number("quantity", "수량", 6).required())
            .param(Param::text("note", "사유"))
            .prefill(shift::whole)
            .run("move", "옮기기"),
    );
    s.button(quant::MODEL, "scrap", Button::new().danger());
    s.dialog(
        DialogView::new("stock.scrap", "못 쓰는 물건을 폐기합니다", quant::MODEL)
            .note("재고에서 빼고 그 금액을 비용으로 돌립니다.")
            .param(Param::number("quantity", "수량", 6).required())
            .param(Param::text("note", "사유").required())
            .prefill(shift::whole)
            .run("scrap", "폐기"),
    );
    s.dialog(counting("stock.count.enter", count::MODEL, "enter").prefill(count::rows));
    s.dialog(counting("stock.count.quants", quant::MODEL, "count").prefill(count::quant_rows));
    s.dialog(
        DialogView::new("stock.revalue", "원가를 조정합니다", product::MODEL)
            .note("남은 재고의 금액이 함께 바뀌고, 차액은 비용이나 이익이 됩니다.")
            .param(Param::number("cost", "새 원가", 6).required())
            .param(Param::text("note", "사유").required())
            .run("revalue", "조정"),
    );
}

/// What a dialog about lots says about them.
struct Lots {
    note: &'static str,
    is_new: bool,
}

fn of_stock() -> Lots {
    Lots {
        note: "꺼낸 번호의 줄에 수량을 적으십시오. 바코드를 찍으면 그 줄로 갑니다.",
        is_new: false,
    }
}

fn of_new_goods() -> Lots {
    Lots {
        note: "물건의 번호를 찍거나 적으십시오. 로트가 여럿이면 줄 끝의 +로 나눕니다. 일련번호를 비워 둔 줄은 받지 않은 것으로 봅니다.",
        is_new: true,
    }
}

fn completing(name: &str, lots: Option<Lots>) -> DialogView {
    let mut columns = vec![Param::text("product", "상품")];
    let mut note = "바코드를 찍으면 그 상품의 줄로 갑니다.";
    let mut what = "수량을";
    let mut can_split = false;
    if let Some(lots) = lots {
        columns.push(Param::text("lots", "번호").placeholder("찍거나 적기"));
        if !lots.is_new {
            columns.push(Param::number("there", "있는 수량", 6).readonly());
        }
        note = lots.note;
        what = "수량과 번호를";
        can_split = lots.is_new;
    }
    columns.push(Param::number("quantity", "수량", 6));
    let mut table = Param::table("moves", "품목", columns);
    if can_split {
        table = table.splits();
    }
    let rest = [("later", "나중에 처리"), ("drop", "처리하지 않음")];
    DialogView::new(name, &format!("옮긴 {what} 적으십시오"), transfer::MODEL)
        .title_when(field("kind").eq("in"), &format!("받은 {what} 적으십시오"))
        .title_when(field("kind").eq("out"), &format!("보낸 {what} 적으십시오"))
        .size(DialogSize::Large)
        .note(note)
        .param(table)
        .param(
            Param::choice("rest", "모자란 것은", &rest)
                .required()
                .default("later")
                .help("나중에 처리할 것은 새 입출고로 남습니다."),
        )
        .param(Param::date("date", "완료일").required())
        .prefill(entry::rows)
        .run("complete", "완료")
}

fn counting(name: &str, model: &str, action: &str) -> DialogView {
    let columns = vec![
        Param::text("product", "상품"),
        Param::number("counted", "실제 수량", 6),
    ];
    DialogView::new(name, "세어 본 수량을 적으십시오", model)
        .size(DialogSize::Large)
        .note("비워 두면 세지 않은 것으로 봅니다. 하나도 없으면 0을 적으십시오.")
        .param(Param::table("counts", "재고", columns))
        .run(action, "적기")
}
