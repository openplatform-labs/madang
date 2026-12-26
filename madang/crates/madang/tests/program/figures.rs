//! Figures that were worked out by hand, with a pencil and from the notes about the business rules, against what real
//! documents of the program come to.

use crate::books::{cell, total};
use crate::firm::{BOUGHT, ENTRY, LINE, MATCH, PAYMENT, PURCHASE, dec};
use app_account::entry::{self, Kind, create_posted, post};
use app_account::invoice;
use app_stock::plan::{self, Plan, Want};
use app_stock::transfer::Kind as Way;
use app_stock::{complete, value};
use mbase::{Clock, Date, DateTime, Res};
use mkernel::*;
use mprogram::standard;
use mui::{Views, declare};

fn day(text: &str) -> Date {
    Date::parse(text).unwrap()
}

/// A new company that keeps its books in this currency.
struct Desk {
    db: Db,
    views: Views,
}

impl Desk {
    fn new(currency: &str) -> Res<Desk> {
        let (registry, views) = declare(standard::MODULES)?;
        let clock = Clock::fixed(DateTime::from_secs(1_798_070_400)?);
        let mut db = Db::in_memory(registry, clock)?;
        db.run(&Ctx::system(), |tx| {
            let currency = tx.xid(&format!("base.currency/{currency}"))?;
            tx.set("res.currency", currency, "active", true)?;
            let company = tx.company().unwrap();
            tx.set("res.company", company, "currency_id", currency)
        })?;
        Ok(Desk {
            db,
            views: views.office,
        })
    }

    fn work<T, F: FnOnce(&mut Tx) -> Res<T>>(&mut self, work: F) -> Res<T> {
        self.db.run(&Ctx::system(), work)
    }
}

fn partner(tx: &mut Tx, name: &str) -> Res<i64> {
    let known = tx.find("res.partner", field("name").eq(name))?;
    match known {
        Some(known) => Ok(known),
        None => tx.create("res.partner", vals! { "name" => name, "type" => "company" }),
    }
}

fn tax(tx: &mut Tx, side: &str, percent: &str, is_included: bool) -> Res<Vec<i64>> {
    let model = tx.xid(&format!("account.tax/{side}_standard"))?;
    let vals = vals! {
        "name" => format!("{percent}% {is_included}"), "use" => side, "kind" => "percent",
        "amount" => dec(percent), "price_included" => is_included, "vat" => "none",
        "account_id" => tx.link("account.tax", model, "account_id")?,
    };
    Ok(vec![tx.create("account.tax", vals)?])
}

fn round_by(tx: &mut Tx, how: &str) -> Res<()> {
    let settings = tx.find("account.settings", Domain::All)?.unwrap();
    tx.set("account.settings", settings, "tax_rounding", how)
}

/// Quantity, price and discount.
type Item<'a> = (&'a str, &'a str, &'a str);

fn document(
    tx: &mut Tx,
    kind: Kind,
    date: &str,
    items: &[Item],
    taxes: &[i64],
    more: Vals,
) -> Res<i64> {
    let mut lines = Vec::new();
    for (quantity, price, discount) in items {
        lines.push(vals! {
            "name" => "물건", "quantity" => dec(quantity), "unit_price" => dec(price),
            "discount" => dec(discount), "tax_ids" => taxes.to_vec(),
        });
    }
    let partner = partner(
        tx,
        if kind.is_sale() {
            "고객"
        } else {
            "공급처"
        },
    )?;
    let vals = more
        .set("partner_id", partner)
        .set("invoice_date", day(date));
    let id = invoice::create(tx, kind, vals, lines)?;
    post(tx, &[id])?;
    Ok(id)
}

/// Untaxed, tax and total.
fn sums(tx: &mut Tx, id: i64) -> Res<[String; 3]> {
    Ok([
        tx.dec(ENTRY, id, "untaxed")?.to_string(),
        tx.dec(ENTRY, id, "tax")?.to_string(),
        tx.dec(ENTRY, id, "total")?.to_string(),
    ])
}

#[test]
fn taxes_of_a_document_and_of_its_lines() -> Res<()> {
    let one: &[Item] = &[("1", "10.03", "0"); 3];
    let square: &[Item] = &[("12.12", "12.12", "0"); 2];
    let third: &[Item] = &[("3", "9.99", "33.33")];
    for (how, items, percent, is_included, wanted) in [
        ("line", one, "21", false, ["30.09", "6.33", "36.42"]),
        ("document", one, "21", false, ["30.09", "6.32", "36.41"]),
        (
            "line",
            &[("1", "21.53", "0"); 2],
            "21",
            true,
            ["35.58", "7.48", "43.06"],
        ),
        (
            "document",
            &[("1", "21.53", "0"); 2],
            "21",
            true,
            ["35.59", "7.47", "43.06"],
        ),
        ("line", square, "23", false, ["293.78", "67.56", "361.34"]),
        (
            "document",
            square,
            "23",
            false,
            ["293.79", "67.57", "361.36"],
        ),
        ("document", third, "15", false, ["19.98", "3", "22.98"]),
        (
            "document",
            &[("10", "10.05", "15")],
            "0",
            false,
            ["85.43", "0", "85.43"],
        ),
    ] {
        let mut desk = Desk::new("USD")?;
        let found = desk.work(|tx| {
            round_by(tx, how)?;
            let taxes = tax(tx, "sale", percent, is_included)?;
            let id = document(tx, Kind::SaleInvoice, "2026-11-02", items, &taxes, vals! {})?;
            sums(tx, id)
        })?;
        assert_eq!(found, wanted, "{how} {items:?}");
    }
    Ok(())
}

#[test]
fn won_have_no_fractions() -> Res<()> {
    for (how, wanted) in [
        ("line", ["3015", "303", "3318"]),
        ("document", ["3015", "302", "3317"]),
    ] {
        let mut desk = Desk::new("KRW")?;
        let found = desk.work(|tx| {
            round_by(tx, how)?;
            let taxes = vec![tx.xid("account.tax/sale_standard")?];
            let items = [("1", "1005", "0"); 3];
            let id = document(
                tx,
                Kind::SaleInvoice,
                "2026-11-02",
                &items,
                &taxes,
                vals! {},
            )?;
            sums(tx, id)
        })?;
        assert_eq!(found, wanted, "{how}");
    }
    Ok(())
}

#[test]
fn what_is_due_when() -> Res<()> {
    let mut desk = Desk::new("USD")?;
    desk.work(|tx| {
        let one = |due: &str, days: i32, day: i32| {
            vec![Cmd::Create(
                vals! { "due" => due, "days" => days, "day" => day },
            )]
        };
        let split = vec![
            Cmd::Create(vals! { "value" => 30, "sequence" => 1 }),
            Cmd::Create(vals! { "value" => 70, "days" => 30, "sequence" => 2 }),
        ];
        type Case<'a> = (&'a str, Vec<Cmd>, &'a [(&'a str, &'a str)]);
        let cases: [Case; 4] = [
            ("days", one("days", 30, 0), &[("2026-03-02", "1000.01")]),
            (
                "tenth",
                one("next_month_day", 0, 10),
                &[("2026-02-10", "1000.01")],
            ),
            (
                "end",
                one("next_month_end", 0, 0),
                &[("2026-02-28", "1000.01")],
            ),
            (
                "split",
                split,
                &[("2026-01-31", "300"), ("2026-03-02", "700.01")],
            ),
        ];
        for (name, lines, wanted) in cases {
            let term = vals! { "name" => name, "line_ids" => lines };
            let term = tx.create("account.payment.term", term)?;
            let items = [("1", "1000.01", "0")];
            let more = vals! { "term_id" => term };
            let id = document(tx, Kind::SaleInvoice, "2026-01-31", &items, &[], more)?;
            let own = field("move_id").eq(id).and(field("kind").eq("due"));
            let mut found = Vec::new();
            for line in tx.search(LINE, own)? {
                let due = tx.date(LINE, line, "due")?.unwrap();
                found.push((due.to_string(), tx.dec(LINE, line, "balance")?.to_string()));
            }
            found.sort();
            let wanted: Vec<(String, String)> = wanted
                .iter()
                .map(|(due, amount)| (due.to_string(), amount.to_string()))
                .collect();
            assert_eq!(found, wanted, "{name}");
        }
        Ok(())
    })
}

/// 100 are worth 80.00 when they are billed and 83.33 when they are paid.
#[test]
fn a_better_rate_when_the_money_comes() -> Res<()> {
    let mut desk = Desk::new("USD")?;
    desk.work(|tx| {
        let euro = tx.xid("base.currency/EUR")?;
        tx.set("res.currency", euro, "active", true)?;
        for (date, value) in [("2026-10-01", "0.8"), ("2026-11-01", "0.8333")] {
            let vals = vals! { "currency_id" => euro, "date" => day(date), "value" => dec(value) };
            tx.create("res.currency.rate", vals)?;
        }
        let items = [("1", "100", "0")];
        let more = || vals! { "currency_id" => euro };
        let whole = document(tx, Kind::SaleInvoice, "2026-10-05", &items, &[], more())?;
        assert_eq!(tx.dec(ENTRY, whole, "book_total")?, dec("80"));
        let paid = |date: &str| vals! { "date" => day(date) };
        tx.run_action(ENTRY, "pay", &[whole], &paid("2026-11-05"))?;
        let gained = field("account_id.code")
            .eq("7020")
            .and(field("state").eq("posted"));
        let lines = tx.search(LINE, gained)?;
        assert_eq!(tx.sum(LINE, &lines, "balance")?, dec("-3.33"));

        let part = document(tx, Kind::SaleInvoice, "2026-10-05", &items, &[], more())?;
        let args = paid("2026-10-06").set("amount", dec("40"));
        tx.run_action(ENTRY, "pay", &[part], &args)?;
        let last = tx.page(MATCH, &Query::new(Domain::All).order("id desc").page(0, 1))?[0];
        assert_eq!(tx.dec(MATCH, last, "amount")?, dec("32"));
        let own = field("move_id").eq(part).and(field("kind").eq("due"));
        let line = tx.search(LINE, own)?[0];
        assert_eq!(tx.dec(LINE, line, "residual")?, dec("48"));
        assert_eq!(tx.dec(ENTRY, part, "residual")?, dec("60"));
        assert_eq!(tx.count(PAYMENT, Domain::All)?, 2);
        Ok(())
    })
}

fn move_goods(tx: &mut Tx, kind: Way, product: i64, quantity: &str, cost: &str) -> Res<()> {
    let mut set = Vals::new();
    if kind == Way::In {
        set.put("unit_cost", dec(cost));
    }
    let warehouse = tx.find("stock.warehouse", Domain::All)?.unwrap();
    let plan = Plan {
        kind,
        warehouse,
        partner: None,
        date: tx.today(),
        origin: String::new(),
        set: Vals::new(),
        wants: vec![Want {
            product,
            quantity: dec(quantity),
            unit: tx.link("product.product", product, "unit_id")?.unwrap(),
            set,
        }],
    };
    let transfer = plan::create(tx, &plan)?.unwrap();
    let today = tx.today();
    complete::complete(tx, transfer, today)?;
    Ok(())
}

/// The amount of the last change of value, the cost afterwards and the value of all that is there.
fn worth(tx: &mut Tx, product: i64) -> Res<[String; 3]> {
    let own = Query::new(field("product_id").eq(product))
        .order("id desc")
        .page(0, 1);
    let last = tx.page(value::MODEL, &own)?[0];
    Ok([
        tx.dec(value::MODEL, last, "amount")?.to_string(),
        tx.dec("product.product", product, "cost")?.to_string(),
        tx.dec(value::MODEL, last, "value_after")?.to_string(),
    ])
}

#[test]
fn the_average_cost() -> Res<()> {
    let mut desk = Desk::new("USD")?;
    desk.work(|tx| {
        let goods = vals! { "name" => "상자", "is_stocked" => true };
        let boxes = tx.create("product.product", goods.clone())?;
        for (kind, quantity, cost, wanted) in [
            (Way::In, "60", "15", ["900", "15", "900"]),
            (Way::In, "140", "15.5", ["2170", "15.35", "3070"]),
            (Way::Out, "190", "", ["-2916.5", "15.35", "153.5"]),
            (Way::In, "70", "16", ["1120", "15.91875", "1273.5"]),
            (Way::Out, "30", "", ["-477.56", "15.91875", "795.94"]),
            (Way::Out, "50", "", ["-795.94", "15.91875", "0"]),
        ] {
            move_goods(tx, kind, boxes, quantity, cost)?;
            assert_eq!(worth(tx, boxes)?, wanted, "{quantity}");
        }
        let cups = tx.create("product.product", goods.set("name", "컵"))?;
        move_goods(tx, Way::In, cups, "10", "5")?;
        move_goods(tx, Way::In, cups, "8", "9")?;
        assert_eq!(worth(tx, cups)?, ["72", "6.777778", "122"]);
        Ok(())
    })
}

/// A dozen for 100 with 10% off is 7.50 for one of them, and what is on the clearing account is what will be billed.
#[test]
fn a_dozen_is_bought() -> Res<()> {
    let mut desk = Desk::new("USD")?;
    desk.work(|tx| {
        let goods = vals! { "name" => "컵", "is_stocked" => true };
        let cups = tx.create("product.product", goods)?;
        let vals = vals! {
            "name" => "묶음 12", "size" => 12,
            "root_id" => tx.link("product.product", cups, "unit_id")?,
        };
        let dozen = tx.create("uom.uom", vals)?;
        let line = vals! {
            "product_id" => cups, "quantity" => 2, "unit_id" => dozen,
            "unit_price" => 100, "discount" => 10, "tax_ids" => Vec::<i64>::new(),
        };
        let vals = vals! {
            "partner_id" => partner(tx, "공급처")?, "line_ids" => vec![Cmd::Create(line)],
        };
        let order = tx.create(PURCHASE, vals)?;
        let today = tx.today();
        app_purchase::order::steps::confirm(tx, order, today)?;
        let line = tx.links(PURCHASE, order, "line_ids")?[0];
        assert_eq!(tx.dec(BOUGHT, line, "untaxed")?, dec("180"));
        let transfer = tx.links(PURCHASE, order, "transfer_ids")?[0];
        complete::complete(tx, transfer, today)?;
        assert_eq!(worth(tx, cups)?, ["180", "7.5", "180"]);
        Ok(())
    })
}

#[test]
fn what_is_ordered_again() -> Res<()> {
    let mut desk = Desk::new("USD")?;
    desk.work(|tx| {
        let warehouse = tx.find("stock.warehouse", Domain::All)?.unwrap();
        for (multiple, wanted) in [("1", "17"), ("6", "18")] {
            let goods = vals! { "name" => format!("컵 {multiple}"), "is_stocked" => true };
            let cups = tx.create("product.product", goods)?;
            move_goods(tx, Way::In, cups, "3", "1")?;
            let vals = vals! {
                "product_id" => cups, "warehouse_id" => warehouse,
                "min" => 5, "max" => 20, "multiple" => dec(multiple),
            };
            let rule = tx.create("stock.reorder", vals)?;
            assert_eq!(tx.dec("stock.reorder", rule, "suggested")?, dec(wanted));
        }
        Ok(())
    })
}

/// The quarter of the notes: capital, two invoices, a bill, a receipt and a refund of a part.
fn a_quarter(tx: &mut Tx) -> Res<()> {
    let account = |tx: &mut Tx, code: &str| tx.xid(&format!("account.account/{code}"));
    let (bank, capital) = (account(tx, "1020")?, account(tx, "3010")?);
    let vals = vals! { "date" => day("2025-12-31") };
    let lines = vec![
        vals! { "account_id" => bank, "debit" => 1000 },
        vals! { "account_id" => capital, "credit" => 1000 },
    ];
    create_posted(tx, vals, lines)?;
    let sold = tax(tx, "sale", "21", false)?;
    let bought = tax(tx, "purchase", "15", false)?;
    let ten = [("1", "10.03", "0"); 3];
    let due = |date: &str| vals! { "term_id" => Value::Null, "due" => day(date) };
    let first = document(
        tx,
        Kind::SaleInvoice,
        "2026-01-05",
        &ten,
        &sold,
        due("2026-01-05"),
    )?;
    let hundred = [("1", "100", "0")];
    let second = document(
        tx,
        Kind::SaleInvoice,
        "2026-02-03",
        &hundred,
        &sold,
        due("2026-03-05"),
    )?;
    let expense = account(tx, "6070")?;
    let bill = vals! {
        "name" => "전기", "quantity" => 1, "unit_price" => 50, "tax_ids" => bought,
        "account_id" => expense,
    };
    let vals = vals! {
        "partner_id" => partner(tx, "공급처")?, "invoice_date" => day("2026-02-05"),
    };
    let bill = invoice::create(tx, Kind::PurchaseBill, vals, vec![bill])?;
    post(tx, &[bill])?;
    let args = vals! { "amount" => 20, "date" => day("2026-02-20") };
    tx.run_action(ENTRY, "pay", &[first], &args)?;
    let args = vals! { "mode" => "draft", "date" => day("2026-03-10") };
    tx.run_action(ENTRY, "reverse", &[second], &args)?;
    let refund = tx.find(ENTRY, field("reversed_id").eq(second))?.unwrap();
    let item = tx.links(ENTRY, refund, "item_ids")?[0];
    tx.set(LINE, item, "unit_price", 20)?;
    entry::post(tx, &[refund])
}

#[test]
fn a_quarter_in_the_reports() -> Res<()> {
    let mut desk = Desk::new("USD")?;
    desk.work(a_quarter)?;
    let views = &desk.views;
    desk.db.run(&Ctx::system(), |tx| {
        let params = vals! { "until" => day("2026-03-31") };
        let trial = (views.report("account.trial")?.run)(tx, &params)?;
        for (name, wanted) in [
            ("1020 보통예금", ["1020", "1020", "0", "0"]),
            ("1110 외상매출금", ["113.21", "157.41", "44.2", "0"]),
            ("1160 부가세대급금", ["7.5", "7.5", "0", "0"]),
            ("2010 외상매입금", ["0", "0", "57.5", "57.5"]),
            ("2050 부가세예수금", ["0", "4.2", "27.32", "23.12"]),
            ("3010 자본금", ["0", "0", "1000", "1000"]),
            ("4010 상품매출", ["0", "20", "130.09", "110.09"]),
            ("6070 수도광열비", ["50", "50", "0", "0"]),
        ] {
            let found = [1, 2, 3, 4].map(|column| cell(&trial, name, column).to_string());
            assert_eq!(found, wanted, "{name}");
        }
        assert_eq!(total(&trial, 2), dec("1259.11"));
        assert_eq!(total(&trial, 3), dec("1259.11"));
        for (on, wanted) in [
            ("2026-02-10", ["121", "0", "36.41", "0", "157.41"]),
            ("2026-02-28", ["121", "0", "16.41", "0", "137.41"]),
            ("2026-03-31", ["0", "96.8", "0", "16.41", "113.21"]),
        ] {
            let params = vals! { "on" => day(on) };
            let aged = (views.report("account.receivable")?.run)(tx, &params)?;
            let found = [1, 2, 3, 4, 7].map(|column| total(&aged, column).to_string());
            assert_eq!(found, wanted, "{on}");
        }
        Ok(())
    })
}

#[test]
fn a_price_from_the_list() -> Res<()> {
    let mut desk = Desk::new("USD")?;
    desk.work(|tx| {
        let goods = vals! { "name" => "컵", "list_price" => 1000 };
        let cups = tx.create("product.product", goods)?;
        let rule = vals! { "scope" => "all", "method" => "discount", "percent" => 5 };
        let list = vals! { "name" => "단골", "rule_ids" => vec![Cmd::Create(rule)] };
        let list = tx.create("product.pricelist", list)?;
        let line = vals! { "product_id" => cups, "quantity" => 3 };
        let vals = vals! {
            "partner_id" => partner(tx, "고객")?, "pricelist_id" => list, "user_id" => Value::Null,
            "line_ids" => vec![Cmd::Create(line)],
        };
        let order = tx.create("sale.order", vals)?;
        let line = tx.links("sale.order", order, "line_ids")?[0];
        let price = tx.dec("sale.order.line", line, "unit_price")?;
        let discount = tx.dec("sale.order.line", line, "discount")?;
        assert_eq!([price, discount], [dec("1000"), dec("5")]);
        assert_eq!(tx.dec("sale.order.line", line, "untaxed")?, dec("2850"));
        Ok(())
    })
}
