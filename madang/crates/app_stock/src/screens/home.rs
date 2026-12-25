use crate::{MANAGER, USER, count, reorder, value};
use app_base::currency;
use mbase::Res;
use mkernel::Tx;
use mui::*;

pub(super) fn screens(s: &mut Screens) {
    s.queue(
        Queue::new("stock.out", "오늘 보낼 것", "stock.out")
            .groups(&[USER])
            .facets(&["now"])
            .second("brief")
            .due("date")
            .action("complete")
            .empty("오늘 보낼 것이 없습니다."),
    );
    s.queue(
        Queue::new("stock.in", "오늘 받을 것", "stock.in")
            .groups(&[USER])
            .facets(&["now"])
            .second("brief")
            .due("date")
            .action("complete")
            .empty("오늘 받을 것이 없습니다."),
    );
    s.queue(
        Queue::new("stock.short", "모자란 상품", reorder::MODEL)
            .facets(&["short"])
            .second("brief")
            .empty("모자란 상품이 없습니다."),
    );
    s.stat(
        Stat::count("stock.tally", "셀 것", count::MODEL)
            .facets(&["state:open"])
            .groups(&[USER]),
    );
    s.stat(
        Stat::count("stock.count", "확정할 실사", count::MODEL)
            .facets(&["state:counted"])
            .groups(&[MANAGER]),
    );
    s.stat(
        Stat::computed("stock.value", "재고 금액", worth)
            .stage("stock")
            .groups(&[MANAGER]),
    );
}

fn worth(tx: &mut Tx) -> Res<Option<StatValue>> {
    let today = tx.today();
    let currency = currency::of_company(tx)?;
    let value = value::value_at(tx, today)?;
    Ok(Some(StatValue {
        amounts: vec![Amount { value, currency }],
        location: "report/stock.ledger".to_string(),
        ..StatValue::default()
    }))
}
