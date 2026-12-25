use super::*;
use app_base::{currency, product};

pub(super) fn screens(s: &mut Screens) {
    s.report(
        view("purchase.products", "상품별 구매", run)
            .note("수량은 상품의 재고 단위입니다. 평균 단가는 할인 뒤, 세금을 뺀 값입니다."),
    );
}

struct Row {
    product: i64,
    name: String,
    quantity: Dec,
    amount: Dec,
}

fn run(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let own = ordered(tx, params)?;
    let mut rows = Vec::new();
    let sums = ["needed", "book_untaxed"];
    for group in tx.group(line::MODEL, own.clone(), &["product_id"], &sums)? {
        let product = group.keys.first().and_then(|key| key.as_ref_id());
        if let (Some(product), [quantity, amount]) = (product, group.sums.as_slice()) {
            rows.push(Row {
                product,
                name: tx.label(product::MODEL, product)?,
                quantity: *quantity,
                amount: *amount,
            });
        }
    }
    rows.sort_by(|one, other| (other.amount, &one.name).cmp(&(one.amount, &other.name)));
    let currency = currency::of_company(tx)?;
    let mut report = Report::new(vec![
        ReportColumn::text("상품"),
        ReportColumn::number("수량"),
        ReportColumn::text("단위"),
        ReportColumn::number("평균 단가"),
        ReportColumn::money("구매 금액"),
        ReportColumn::number("비중(%)").digits(1),
    ]);
    let mut total = Dec::ZERO;
    for row in &rows {
        total = total.add(row.amount)?;
    }
    for row in rows.iter().take(MOST) {
        let average = if row.quantity.is_zero() {
            ReportCell::Blank
        } else {
            let price = row.amount.div(row.quantity)?.round_digits(2)?;
            text(&price.shown())
        };
        let unit = tx.link_label(product::MODEL, row.product, "unit_id")?;
        let cells = vec![
            text(&row.name),
            text(&row.quantity.shown()),
            text(&unit),
            average,
            ReportCell::Money(row.amount, currency),
            percent(row.amount, total)?,
        ];
        let own = own.clone().and(field("product_id").eq(row.product));
        report.row(ReportRow::new(cells).opens(items(own, &row.name)));
    }
    report.totals = vec![
        text("합계"),
        ReportCell::Blank,
        ReportCell::Blank,
        ReportCell::Blank,
        ReportCell::Money(total, currency),
        ReportCell::Blank,
    ];
    if rows.len() > MOST {
        report.note = cut_note(rows.len());
    }
    Ok(report)
}
