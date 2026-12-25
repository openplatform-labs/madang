//! How long work on 50,000 order lines takes. `cargo test --release -p mkernel speed -- --ignored --nocapture`

use crate::shop::{builder, clock, dec, fill, order};
use mbase::Res;
use mkernel::*;
use std::path::Path;

const ORDERS: usize = 5_000;

fn timed<T, F: FnOnce() -> T>(what: &str, work: F) -> T {
    let start = mbase::platform::now_millis();
    let result = work();
    println!(
        "{what}: {} ms",
        mbase::platform::now_millis().saturating_sub(start)
    );
    result
}

#[test]
#[ignore = "measures, checks little"]
fn fifty_thousand_lines() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("mkernel-speed");
    let _ = std::fs::remove_dir_all(&dir);
    let db = Db::open(&dir, builder().unwrap().build().unwrap(), clock()).unwrap();
    let mut shop = fill(db).unwrap();
    let (kim, lee, tea, cup) = (shop.kim, shop.lee, shop.tea, shop.cup);
    let row = |place: usize| {
        let quantity = i32::try_from(place.checked_rem(9).unwrap()).unwrap();
        let lines = [(tea, quantity), (cup, 1), (tea, 2), (tea, 3), (cup, 2)];
        order(
            if place.is_multiple_of(3) { lee } else { kim },
            &[lines, lines].concat(),
        )
    };
    let ids = timed(
        "create 5,000 orders with 50,000 lines in one transaction",
        || {
            shop.run(|tx| tx.create_many("shop.order", (0..ORDERS).map(row).collect()))
                .unwrap()
        },
    );
    shop.run(|tx| {
        assert_eq!(tx.count("shop.line", Domain::All)?, 50_000);
        Ok(())
    })
    .unwrap();
    timed("create one more order with 10 lines", || {
        shop.run(|tx| tx.create("shop.order", row(1))).unwrap()
    });
    timed(
        "100 transactions, each changing one line and its totals",
        || {
            for id in ids.iter().take(100) {
                shop.run(|tx| {
                    let line = tx.links("shop.order", *id, "line_ids")?[0];
                    tx.set("shop.line", line, "quantity", 7)
                })
                .unwrap();
            }
        },
    );
    timed("write the quantity of all lines, with all totals", || {
        shop.run(|tx| {
            let lines = tx.search("shop.line", Domain::All)?;
            tx.write("shop.line", &lines, vals! { "quantity" => 4 })
        })
        .unwrap();
    });
    let clerk = Ctx::user(shop.user("clerk", &["shop.clerk"]).unwrap());
    for (who, ctx) in [("system", Ctx::system()), ("clerk", clerk)] {
        let domain = field("order_id.partner_id")
            .eq(lee)
            .and(field("subtotal").gt(dec(10_000)));
        let query = Query::new(domain).order("subtotal desc, id").page(0, 80);
        let found = timed(
            &format!("filtered and sorted search of lines as {who}"),
            || {
                shop.db
                    .run(&ctx, |tx| tx.page("shop.line", &query))
                    .unwrap()
            },
        );
        assert_eq!(found.len(), 80);
        let query = Query::new(field("partner_id").eq(lee))
            .order("total desc, id")
            .page(0, 80);
        timed(
            &format!("filtered and sorted search of orders as {who}"),
            || {
                shop.db
                    .run(&ctx, |tx| tx.page("shop.order", &query))
                    .unwrap()
            },
        );
        timed(
            &format!("orders by partner and month with sums as {who}"),
            || {
                shop.db
                    .run(&ctx, |tx| {
                        tx.group(
                            "shop.order",
                            Domain::All,
                            &["partner_id", "date:month"],
                            &["total"],
                        )
                    })
                    .unwrap()
            },
        );
    }
    timed("snapshot", || shop.db.checkpoint().unwrap());
    let size = std::fs::metadata(dir.join("snapshot")).unwrap().len();
    println!("snapshot size: {size} bytes");
    drop(shop);
    let mut db = timed("open again", || {
        Db::open(&dir, builder().unwrap().build().unwrap(), clock()).unwrap()
    });
    timed("audit", || db.audit().unwrap());
    drop(db);
    std::fs::remove_dir_all(&dir).unwrap();
}

const NAMES: usize = 200_000;
/// In milliseconds. A person who types waits for each of these.
const LIMIT: i64 = 100;

#[test]
#[ignore = "takes some seconds in a release build"]
fn a_picker_over_200_000_names() {
    let mut b = Builder::new();
    b.model("speed.person", "사람")
        .field("name", text("이름").required())
        .field("phone", text("전화"))
        .field("email", text("이메일"))
        .field("parent_id", many2one("회사", "speed.person"))
        .search_by(&["name", "phone", "email", "parent_id.name"])
        .order("name")
        .done()
        .unwrap();
    let mut db = Db::in_memory(b.build().unwrap(), clock()).unwrap();
    let numbers: Vec<usize> = (0..NAMES).collect();
    for numbers in numbers.chunks(20_000) {
        let row = |number: &usize| {
            let company = i64::try_from(number.wrapping_rem(500).max(1)).unwrap();
            vals! {
                "name" => format!("홍길동 (주)대한상사 {number}"),
                "phone" => format!("010-{number:08}"),
                "email" => format!("person{number}@company.example"),
                "parent_id" => (*number > 1_000).then_some(company),
            }
        };
        let rows = numbers.iter().map(row).collect();
        db.run(&Ctx::system(), |tx| tx.create_many("speed.person", rows))
            .unwrap();
    }
    for typed in [
        "홍",
        "ㅎㄱㄷ",
        "상사 1999",
        "010-0019",
        "없는 이름",
        "@company",
    ] {
        let start = mbase::platform::now_millis();
        db.run(&Ctx::system(), |tx| {
            tx.suggest("speed.person", typed, Domain::All, 8)
        })
        .unwrap();
        let took = mbase::platform::now_millis().saturating_sub(start);
        println!("{typed}: {took} ms");
        assert!(took < LIMIT, "{typed} took {took} ms");
    }
    // As many groups as records is the worst that can be asked for, and nobody does so while a person waits.
    let start = mbase::platform::now_millis();
    let groups = db
        .run(&Ctx::system(), |tx| {
            tx.group("speed.person", Domain::All, &["name", "parent_id"], &[])
        })
        .unwrap();
    let took = mbase::platform::now_millis().saturating_sub(start);
    println!("{} groups: {took} ms", groups.len());
    assert!(took < 20 * LIMIT, "groups took {took} ms");
}

/// Nearly all lines are of the same state and lead to the same kind of order, and one order has only two of them.
#[test]
#[ignore = "takes some seconds in a release build"]
fn a_few_lines_among_200_000() {
    let mut b = Builder::new();
    b.model("speed.order", "주문")
        .field("name", text("이름"))
        .field("kind", choice("종류", &[("out", "출고"), ("in", "입고")]))
        .done()
        .unwrap();
    b.model("speed.line", "품목")
        .field("order_id", many2one("주문", "speed.order"))
        .field(
            "state",
            choice("상태", &[("open", "열림"), ("done", "완료")]),
        )
        .done()
        .unwrap();
    let mut db = Db::in_memory(b.build().unwrap(), clock()).unwrap();
    let mut last = 0;
    for _ in 0..10 {
        let orders = vec![vals! { "kind" => "out" }; NAMES / 20];
        db.run(&Ctx::system(), |tx| {
            let orders = tx.create_many("speed.order", orders)?;
            let row = |id: &i64| vals! { "order_id" => *id, "state" => "done" };
            let rows = orders.iter().chain(&orders).map(row).collect();
            last = *orders.last().unwrap();
            tx.create_many("speed.line", rows)
        })
        .unwrap();
    }
    let lines = field("state")
        .eq("done")
        .and(field("order_id.kind").eq("out"))
        .and(field("order_id").eq(last));
    let start = mbase::platform::now_millis();
    db.run(&Ctx::system(), |tx| {
        for _ in 0..100 {
            // Another search in between, because the last one is remembered.
            tx.find("speed.order", field("id").eq(last))?;
            assert_eq!(tx.search("speed.line", lines.clone())?.len(), 2);
        }
        Ok(())
    })
    .unwrap();
    let took = mbase::platform::now_millis().saturating_sub(start);
    println!("100 searches: {took} ms");
    assert!(took < LIMIT, "100 searches took {took} ms");
}

/// Each of the lines has a price that a user may set, and that waits for something computed on all of them.
#[test]
#[ignore = "takes some seconds in a release build"]
fn one_change_for_20_000_lines() {
    fn label(tx: &mut Tx, ids: &[i64]) -> Res<()> {
        for id in ids {
            let name = tx.text("speed.line", *id, "order_id.name")?;
            tx.assign("speed.line", *id, "label", name)?;
        }
        Ok(())
    }
    fn price(tx: &mut Tx, ids: &[i64]) -> Res<()> {
        for id in ids {
            let length = tx.text("speed.line", *id, "label")?.len();
            tx.assign("speed.line", *id, "price", length)?;
        }
        Ok(())
    }
    let mut b = Builder::new();
    b.model("speed.order", "주문")
        .field("name", text("이름"))
        .done()
        .unwrap();
    b.model("speed.line", "품목")
        .field("order_id", many2one("주문", "speed.order"))
        .field(
            "label",
            text("제목").compute(label, &["order_id.name"]).stored(),
        )
        .field(
            "price",
            integer("값").compute(price, &["label"]).stored().editable(),
        )
        .done()
        .unwrap();
    let mut db = Db::in_memory(b.build().unwrap(), clock()).unwrap();
    let order = db
        .run(&Ctx::system(), |tx| {
            let order = tx.create("speed.order", vals! { "name" => "a" })?;
            let lines = vec![vals! { "order_id" => order }; NAMES / 10];
            tx.create_many("speed.line", lines)?;
            Ok(order)
        })
        .unwrap();
    let start = mbase::platform::now_millis();
    db.run(&Ctx::system(), |tx| {
        tx.set("speed.order", order, "name", "abc")?;
        assert_eq!(tx.count("speed.line", field("price").eq(3))?, NAMES / 10);
        Ok(())
    })
    .unwrap();
    let took = mbase::platform::now_millis().saturating_sub(start);
    println!("20,000 lines: {took} ms");
    assert!(took < 5 * LIMIT, "20,000 lines took {took} ms");
}
