//! The screens of the rental.

use mbase::Res;
use mkernel::*;
use mui::*;

pub fn screens(s: &mut Screens) {
    s.stage("rental", "대여", StageIcon::Sale);
    s.tones(
        "rental.loan",
        "state",
        &[("open", Tone::Info), ("done", Tone::Good)],
    );
    s.button("rental.loan", "hand_out", Button::new().icon(Icon::Truck));
    s.button(
        "rental.loan",
        "take_back",
        Button::new().icon(Icon::Undo).asks("rental.take_back"),
    );
    register_loans(s);
    register_items(s);
    s.queue(
        Queue::new("rental.back", "돌려받을 장비", "rental.loan")
            .facets(&["state:open"])
            .second("customer")
            .amount("total")
            .due("date")
            .action("take_back"),
    );
    s.stat(Stat::sum("rental.out", "대여 중 금액", "rental.loan", "total").facets(&["state:open"]));
    s.report(
        ReportView::new("rental.by_item", "장비별 대여", days_by_item)
            .stage("rental")
            .param(Param::date("since", "시작일")),
    );
}

fn register_loans(s: &mut Screens) {
    s.list(
        ListView::new("rental.loan", "대여")
            .stage("rental")
            .columns(&["name", "customer", "date", "state"])
            .column(Column::new("total").sum())
            .facet_each("state")
            .facet(Facet::new("today", "오늘", field("date").eq(today())).group("date"))
            .group_by(&["state", "customer", "date:month"])
            .sort("date desc")
            .todo("state:open")
            .bulk("hand_out")
            .board(
                BoardView::by("state")
                    .title("customer")
                    .second("name")
                    .amount("total")
                    .moves(Moves::each(&[("open", "hand_out"), ("done", "take_back")])),
            )
            .chart(ChartView::bar("date:month").sum("total"))
            .new_button("새 대여")
            .empty("대여가 없습니다. 첫 대여를 만드십시오."),
    );
    s.form(
        FormView::new("rental.loan")
            .track("state", &[])
            .amount("합계", "total")
            .facts(&["customer", "date"])
            .next("hand_out")
            .next("take_back")
            .locked_when(field("state").ne("draft"))
            .step(Step::this("loan", "대여"))
            .section(
                Section::new("main", "대여 정보")
                    .item(Item::new("customer").placeholder("이름이나 상호"))
                    .fields(&["date", "company_id"]),
            )
            .lines(
                Lines::new("line_ids", "품목")
                    .column(LineField::new("item_id").wide())
                    .column(LineField::new("days").narrow())
                    .columns(&["price", "amount"]),
            )
            .totals(Totals::new().total("합계", "total")),
    );
    s.dialog(
        DialogView::new("rental.take_back", "장비를 돌려받습니다", "rental.loan")
            .note("상태가 반납으로 바뀝니다.")
            .param(Param::multiline("note", "메모").placeholder("흠집이나 빠진 부품"))
            .run("take_back", "반납"),
    );
}

fn register_items(s: &mut Screens) {
    s.list(
        ListView::new("rental.item", "장비")
            .stage("rental")
            .columns(&["name", "price"]),
    );
    s.form(
        FormView::new("rental.item")
            .section(Section::new("main", "장비").fields(&["name", "price", "active"])),
    );
}

/// How long each piece of equipment was out.
fn days_by_item(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let mut lines = Domain::All;
    if let Value::Date(since) = params.value("since") {
        lines = field("loan_id.date").ge(since);
    }
    let mut report = Report::new(vec![
        ReportColumn::text("장비"),
        ReportColumn::number("일수").digits(0),
        ReportColumn::number("금액").digits(0),
    ]);
    for group in tx.group("rental.line", lines, &["item_id"], &["days", "amount"])? {
        let mut cells = vec![ReportCell::Text(group.labels.join(""))];
        cells.extend(group.sums.iter().map(|sum| ReportCell::Number(*sum)));
        let item = group.keys.iter().find_map(|key| key.as_ref_id());
        report.row(match item {
            Some(item) => ReportRow::new(cells).opens(Outcome::open("rental.item", item)),
            None => ReportRow::new(cells),
        });
    }
    Ok(report)
}
