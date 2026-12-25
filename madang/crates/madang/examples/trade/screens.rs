use crate::{bill, delivery, order};
use mbase::{Dec, Res};
use mkernel::*;
use mui::*;

pub fn screens(s: &mut Screens) {
    s.tones(
        order::MODEL,
        "state",
        &[
            ("open", Tone::Info),
            ("done", Tone::Good),
            ("cancel", Tone::Bad),
        ],
    );
    s.tones(
        delivery::MODEL,
        "state",
        &[("ready", Tone::Warn), ("done", Tone::Good)],
    );
    s.tones(
        bill::MODEL,
        "state",
        &[("open", Tone::Warn), ("paid", Tone::Good)],
    );
    orders(s);
    deliveries(s);
    bills(s);
    s.queue(
        Queue::new("trade.ship", "내보낼 납품", delivery::MODEL)
            .facets(&["state:ready"])
            .second("partner_id")
            .amount("order_id.total")
            .due("due")
            .action("ship"),
    );
    s.queue(
        Queue::new("trade.pay", "받을 돈", bill::MODEL)
            .facets(&["state:open"])
            .second("partner_id")
            .amount("total")
            .due("due")
            .action("pay"),
    );
    s.stat(
        Stat::sum("trade.open", "진행 중인 주문", order::MODEL, "total").facets(&["state:open"]),
    );
    s.report(
        ReportView::new("trade.products", "상품별 주문", by_product)
            .stage("sale")
            .note("확정한 주문만 셉니다.")
            .param(Param::date("since", "시작일"))
            .param(Param::date("until", "종료일"))
            .param(Param::record("partner", "거래처", "res.partner").placeholder("모든 거래처")),
    );
}

fn orders(s: &mut Screens) {
    s.button(order::MODEL, "bill", Button::new().asks("trade.bill"));
    s.button(order::MODEL, "cancel", Button::new().danger());
    s.list(
        ListView::new(order::MODEL, "주문")
            .stage("sale")
            .columns(&["name", "partner_id", "date"])
            .column(Column::new("due").due())
            .columns(&["state"])
            .column(Column::new("total").sum())
            .column(Column::new("unbilled").sum().hide_narrow())
            .facet_each("state")
            .group_by(&["partner_id", "state", "date:month"])
            .todo("state:draft")
            .bulk("confirm")
            .board(
                BoardView::by("state")
                    .title("partner_id")
                    .second("name")
                    .amount("total")
                    .moves(Moves::each(&[("open", "confirm"), ("cancel", "cancel")])),
            )
            .chart(ChartView::bar("date:month").sum("total"))
            .new_button("새 주문")
            .empty("주문이 없습니다. 첫 주문을 만드십시오."),
    );
    s.form(
        FormView::new(order::MODEL)
            .track("state", &["cancel"])
            .amount("합계", "total")
            .facts(&["partner_id", "date", "due"])
            .next("confirm")
            .next_when("bill", field("unbilled").gt(0))
            .locked_when(field("state").ne("draft"))
            .step(Step::this("order", "주문"))
            .step(Step::new("delivery", "납품", "delivery_ids").hint("확정하면 생깁니다."))
            .step(Step::new("bill", "청구", "bill_ids").hint("아직 청구하지 않았습니다."))
            .section(Section::new("main", "주문 정보").fields(&[
                "partner_id",
                "date",
                "due",
                "currency_id",
            ]))
            .lines(
                Lines::new("line_ids", "품목")
                    .column(LineField::new("product_id").wide())
                    .columns(&["name"])
                    .column(LineField::new("quantity").narrow())
                    .columns(&["unit_id", "unit_price"])
                    .column(LineField::new("discount").narrow())
                    .columns(&["tax_ids", "untaxed"])
                    .sections("kind", "name")
                    .sequence("sequence")
                    .empty("품목이 없습니다. 상품을 골라 줄을 더하십시오."),
            )
            .totals(
                Totals::new()
                    .row("공급가액", "untaxed")
                    .row("세액", "tax")
                    .total("합계", "total")
                    .due("청구할 금액", "unbilled"),
            ),
    );
    s.dialog(
        DialogView::new("trade.bill", "청구서를 만듭니다", order::MODEL)
            .note("남은 금액을 모두 청구하거나, 합계의 일부를 먼저 청구합니다.")
            .param(
                Param::choice(
                    "part",
                    "얼마를",
                    &[("rest", "남은 금액 모두"), ("percent", "합계의 일부")],
                )
                .required(),
            )
            .param(Param::number("percent", "비율(%)", 2).help("일부만 청구할 때 적습니다."))
            .param(Param::date("due", "지급 기한"))
            .prefill(bill::rest_of)
            .run("bill", "청구서 만들기"),
    );
}

fn deliveries(s: &mut Screens) {
    s.button(
        delivery::MODEL,
        "ship",
        Button::new().icon(Icon::Truck).asks("trade.ship"),
    );
    s.list(
        ListView::new(delivery::MODEL, "납품")
            .stage("stock")
            .columns(&["name", "partner_id", "order_id"])
            .column(Column::new("due").due())
            .columns(&["state", "shipped", "carrier"])
            .facet_each("state")
            .todo("state:ready")
            .bulk("ship"),
    );
    s.form(
        FormView::new(delivery::MODEL)
            .track("state", &["cancel"])
            .facts(&["partner_id", "due"])
            .flow_of("order_id")
            .next("ship")
            .no_create()
            .section(
                Section::new("main", "납품")
                    .fields(&["order_id", "partner_id", "due", "shipped"])
                    .fields(&["carrier", "boxes"]),
            ),
    );
    s.dialog(
        DialogView::new("trade.ship", "물건을 내보냅니다", delivery::MODEL)
            .param(Param::text("carrier", "운송사").required())
            .param(Param::number("boxes", "상자", 0).default(1))
            .run("ship", "출고"),
    );
}

fn bills(s: &mut Screens) {
    s.list(
        ListView::new(bill::MODEL, "청구서")
            .stage("account")
            .columns(&["name", "partner_id", "order_id", "date"])
            .column(Column::new("due").due())
            .columns(&["state"])
            .column(Column::new("total").sum())
            .facet_each("state")
            .todo("state:open")
            .no_new_button(),
    );
    s.form(
        FormView::new(bill::MODEL)
            .track("state", &[])
            .amount("청구액", "total")
            .facts(&["partner_id", "due"])
            .flow_of("order_id")
            .next("pay")
            .no_create()
            .locked_when(field("state").eq("paid"))
            .section(Section::new("main", "청구").fields(&[
                "partner_id",
                "order_id",
                "date",
                "due",
            ])),
    );
}

fn by_product(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let counted = ["open", "done"];
    let mut lines = field("order_id.state").is_in(counted);
    lines = lines.and(field("product_id").is_set());
    if let Value::Date(since) = params.value("since") {
        lines = lines.and(field("order_id.date").ge(since));
    }
    if let Value::Date(until) = params.value("until") {
        lines = lines.and(field("order_id.date").le(until));
    }
    if let Some(partner) = params.value("partner").as_ref_id() {
        lines = lines.and(field("order_id.partner_id").eq(partner));
    }
    let mut report = Report::new(vec![
        ReportColumn::text("상품"),
        ReportColumn::number("수량").digits(0),
        ReportColumn::money("공급가액"),
        ReportColumn::money("세액"),
    ]);
    let by = ["product_id", "currency_id"];
    let mut all_untaxed = Dec::ZERO;
    let mut all_tax = Dec::ZERO;
    let mut last = None;
    for group in tx.group(order::LINES, lines, &by, &["quantity", "untaxed", "tax"])? {
        let (Some(product), Some(currency)) = (
            group.keys.first().and_then(|key| key.as_ref_id()),
            group.keys.get(1).and_then(|key| key.as_ref_id()),
        ) else {
            continue;
        };
        let [quantity, untaxed, tax] = group.sums.as_slice() else {
            continue;
        };
        let name = group.labels.first().cloned().unwrap_or_default();
        let orders = field("line_ids.product_id")
            .eq(product)
            .and(field("state").is_in(counted));
        let row = ReportRow::new(vec![
            ReportCell::Text(name),
            ReportCell::Number(*quantity),
            ReportCell::Money(*untaxed, currency),
            ReportCell::Money(*tax, currency),
        ]);
        report.row(row.opens(Outcome::OpenList {
            model: order::MODEL.to_string(),
            domain: orders,
            title: "이 상품의 주문".to_string(),
        }));
        all_untaxed = all_untaxed.add(*untaxed)?;
        all_tax = all_tax.add(*tax)?;
        last = Some(currency);
    }
    if let Some(currency) = last {
        report.totals = vec![
            ReportCell::Text("합계".to_string()),
            ReportCell::Blank,
            ReportCell::Money(all_untaxed, currency),
            ReportCell::Money(all_tax, currency),
        ];
        report.chart = Some(ReportChart {
            kind: ChartKind::Bar,
            title: "상품별 공급가액".to_string(),
            names: 0,
            values: vec![2],
        });
    }
    Ok(report)
}
