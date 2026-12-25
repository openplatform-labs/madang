use crate::shop::{Shop, day, dec, order, refused};
use mkernel::*;

fn labels(groups: &[Group]) -> Vec<(String, usize, String)> {
    groups
        .iter()
        .map(|it| (it.labels.join("/"), it.count, it.sums[0].to_string()))
        .collect()
}

fn filled() -> Shop {
    let mut shop = Shop::new().unwrap();
    let (kim, lee, tea) = (shop.kim, shop.lee, shop.tea);
    let rows = [
        (kim, "2026-01-31", 1),
        (lee, "2026-02-01", 2),
        (kim, "2026-03-31", 4),
        (kim, "2027-04-01", 8),
    ];
    shop.run(|tx| {
        for (partner, date, quantity) in rows {
            tx.create(
                "shop.order",
                order(partner, &[(tea, quantity)]).set("date", day(date)),
            )?;
        }
        let last = tx.create("shop.order", order(lee, &[]).set("date", Value::Null))?;
        tx.set("shop.order", last, "note", "날짜 없음")
    })
    .unwrap();
    shop
}

#[test]
fn counts_and_sums_by_value_and_period() {
    let mut shop = filled();
    shop.run(|tx| {
        let by = |tx: &mut Tx, by: &[&str]| tx.group("shop.order", Domain::All, by, &["total"]);
        let row =
            |label: &str, count: usize, sum: &str| (label.to_string(), count, sum.to_string());
        let partners = by(tx, &["partner_id"])?;
        assert_eq!(
            labels(&partners),
            [row("김가네", 3, "19500"), row("이가네", 2, "3000")]
        );
        let quarters = by(tx, &["date:quarter"])?;
        let want = [
            row("2026년 1분기", 3, "10500"),
            row("2027년 2분기", 1, "12000"),
            row("", 1, "0"),
        ];
        assert_eq!(labels(&quarters), want);
        assert_eq!(quarters[0].keys, [day("2026-01-01").into()]);
        let both = by(tx, &["date:year", "partner_id"])?;
        assert_eq!(both.len(), 4);
        assert_eq!(both[0].labels, ["2026년", "김가네"]);
        // The condition of a group finds exactly its records.
        for period in [
            "date:day",
            "date:week",
            "date:month",
            "create_date:month",
            "state",
            "is_big",
            "line_count",
        ] {
            let mut seen = Vec::new();
            for group in by(tx, &[period, "partner_id.name"])? {
                let ids = tx.search("shop.order", group.domain)?;
                assert_eq!(ids.len(), group.count, "{period}");
                assert_eq!(tx.sum("shop.order", &ids, "total")?, group.sums[0]);
                seen.extend(ids);
            }
            seen.sort_unstable();
            assert_eq!(seen, vec![1, 2, 3, 4, 5], "{period}");
        }
        let all = by(tx, &[])?;
        assert_eq!(
            (all.len(), all[0].count, all[0].sums[0]),
            (1, 5, dec(22_500))
        );
        assert!(
            tx.group("shop.order", Domain::Nothing, &["state"], &[])?
                .is_empty()
        );
        assert!(refused(by(tx, &["line_ids"])).starts_with("bug:"));
        assert!(refused(by(tx, &["state:month"])).starts_with("bug:"));
        assert!(refused(tx.group("shop.order", Domain::All, &[], &["note"])).starts_with("bug:"));
        Ok(())
    })
    .unwrap();
}

#[test]
fn an_x2many_condition_counts_each_record_once() {
    let mut shop = Shop::new().unwrap();
    let tea = shop.tea;
    shop.order(&[(tea, 1), (tea, 2)]).unwrap();
    shop.run(|tx| {
        let many = field("line_ids.quantity").gt(0);
        assert_eq!(tx.count("shop.order", many.clone())?, 1);
        assert_eq!(
            tx.group("shop.order", many, &["state"], &["total"])?[0].sums,
            [dec(4500)]
        );
        Ok(())
    })
    .unwrap();
}
