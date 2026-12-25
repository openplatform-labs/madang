use crate::setup::*;
use app_account::entry::{Kind, LINE, MODEL};
use app_account::{matching, payment};
use mbase::{Dec, Res};
use mkernel::*;

/// Dollars at 1,300 won in November and 1,350 in December.
fn dollars(tx: &mut Tx) -> Res<i64> {
    let usd = currency(tx, "USD")?;
    tx.set("res.currency", usd, "active", true)?;
    rate(tx, "USD", "2026-11-01", "1300")?;
    rate(tx, "USD", "2026-12-01", "1350")?;
    Ok(usd)
}

fn invoice(tx: &mut Tx, kind: Kind, price: &str) -> Res<i64> {
    let usd = dollars(tx)?;
    let partner = partner(tx, "Alder Trading")?;
    let zero = tax(
        tx,
        if kind.is_sale() {
            "sale_zero"
        } else {
            "purchase_zero"
        },
    )?;
    let vals = vals! {
        "partner_id" => partner,
        "invoice_date" => day("2026-11-10"),
        "currency_id" => usd,
    };
    let items = vec![item("Paper", "1", price).set("tax_ids", vec![zero])];
    let id = app_account::invoice::create(tx, kind, vals, items)?;
    app_account::entry::post(tx, &[id])?;
    Ok(id)
}

fn balance(tx: &mut Tx, code: &str) -> Res<Dec> {
    let account = account(tx, code)?;
    let wanted = field("account_id")
        .eq(account)
        .and(field("state").eq("posted"));
    let lines = tx.search(LINE, wanted)?;
    tx.sum(LINE, &lines, "balance")
}

#[test]
fn a_better_rate_is_a_gain() -> Res<()> {
    run(|tx| {
        let id = invoice(tx, Kind::SaleInvoice, "100")?;
        assert_eq!(
            tx.text(MODEL, id, "rate_text")?,
            "1 USD = 1,300 KRW (2026-11-01)"
        );
        assert_eq!(tx.dec(MODEL, id, "book_total")?, dec("130000"));
        let paid = pay(tx, &[id], vals! { "date" => day("2026-12-10") })?;
        assert_eq!(tx.dec(payment::MODEL, paid, "book_amount")?, dec("135000"));
        assert_eq!(standing(tx, id)?.3, "paid");
        assert_eq!(balance(tx, "1110")?, Dec::ZERO);
        assert_eq!(balance(tx, "7020")?, dec("-5000"));
        let matched = matches(tx)?;
        assert_eq!(matched.len(), 2);
        let entry = tx
            .link(matching::MODEL, matched[0], "exchange_move_id")?
            .unwrap();
        assert_eq!(tx.text(MODEL, entry, "name")?, "FX/2026/00001");
        Ok(())
    })
}

#[test]
fn each_part_takes_its_share_and_nothing_is_left() -> Res<()> {
    run(|tx| {
        let id = invoice(tx, Kind::PurchaseBill, "100.01")?;
        assert_eq!(tx.dec(MODEL, id, "book_total")?, dec("130013"));
        for amount in ["33.33", "33.33", "33.35"] {
            pay(
                tx,
                &[id],
                vals! { "date" => day("2026-12-10"), "amount" => dec(amount) },
            )?;
        }
        assert_eq!(standing(tx, id)?.2, "0");
        assert_eq!(balance(tx, "2010")?, Dec::ZERO);
        // 100.01 dollars cost 50 won more each, but the rounding of each payment counts too.
        assert_eq!(
            balance(tx, "8020")?,
            balance(tx, "1020")?.neg()?.sub(dec("130013"))?
        );
        Ok(())
    })
}

#[test]
fn undoing_a_match_takes_the_difference_back() -> Res<()> {
    run(|tx| {
        let id = invoice(tx, Kind::SaleInvoice, "100")?;
        let paid = pay(tx, &[id], vals! { "date" => day("2026-12-10") })?;
        let made = matches(tx)?;
        let result = tx.attempt(|tx| matching::undo(tx, &[made[1]]));
        assert!(refusal(result).contains("원래의 맞춤"));
        matching::undo(tx, &[made[0]])?;
        assert_eq!(standing(tx, id)?.2, "100");
        assert_eq!(balance(tx, "7020")?, Dec::ZERO);
        assert_eq!(tx.dec(payment::MODEL, paid, "unmatched")?, dec("100"));
        // The two entries of the difference settle each other, so nothing of them is open.
        let open = field("is_open").eq(true);
        assert_eq!(tx.count(LINE, open)?, 2);
        tx.run_action(payment::MODEL, "settle", &[paid], &vals! {})?;
        assert_eq!(standing(tx, id)?.3, "paid");
        assert_eq!(balance(tx, "7020")?, dec("-5000"));
        Ok(())
    })
}

/// What really came in may differ from the rate of the day.
#[test]
fn the_bank_has_its_own_rate() -> Res<()> {
    run(|tx| {
        let id = invoice(tx, Kind::SaleInvoice, "100")?;
        let args = vals! { "date" => day("2026-12-10"), "book_amount" => dec("134200") };
        pay(tx, &[id], args)?;
        assert_eq!(balance(tx, "1020")?, dec("134200"));
        assert_eq!(balance(tx, "7020")?, dec("-4200"));
        Ok(())
    })
}

#[test]
fn an_amount_for_each_unit_needs_the_own_currency() -> Res<()> {
    run(|tx| {
        let usd = dollars(tx)?;
        let vals = vals! {
            "name" => "폐기물부담금",
            "kind" => "fixed",
            "amount" => dec("50"),
            "account_id" => account(tx, "2050")?,
        };
        let fixed = tx.create("account.tax", vals)?;
        let partner = partner(tx, "Alder Trading")?;
        let vals = vals! { "partner_id" => partner, "currency_id" => usd };
        let items = vec![item("Paper", "3", "10").set("tax_ids", vec![fixed])];
        let id = app_account::invoice::create(tx, Kind::SaleInvoice, vals, items)?;
        let result = tx.attempt(|tx| app_account::entry::post(tx, &[id]));
        assert!(refusal(result).contains("폐기물부담금"));
        Ok(())
    })
}

/// Lines that are converted one by one may miss the converted total by a won.
#[test]
fn what_the_lines_come_to_is_what_is_owed() -> Res<()> {
    run(|tx| {
        let usd = dollars(tx)?;
        rate(tx, "USD", "2026-12-15", "1333.33")?;
        let partner = partner(tx, "Alder Trading")?;
        let vals = vals! {
            "partner_id" => partner,
            "currency_id" => usd,
            "invoice_date" => day("2026-12-16"),
        };
        let items = (1..8).map(|_| item("Paper", "1", "0.37")).collect();
        let id = app_account::invoice::create(tx, Kind::SaleInvoice, vals, items)?;
        app_account::entry::post(tx, &[id])?;
        // 7 times 0.37 is 2.59, and the tax 0.26.
        assert_eq!(tx.dec(MODEL, id, "total")?, dec("2.85"));
        let line = receivable(tx, id)?;
        assert_eq!(tx.dec(LINE, line, "debit")?, dec("3800"));
        Ok(())
    })
}

/// Otherwise what is booked and what is computed from the documents would be two things.
#[test]
fn a_currency_in_the_books_keeps_its_smallest_amount() -> Res<()> {
    run(|tx| {
        let usd = currency(tx, "USD")?;
        tx.set("res.currency", usd, "rounding", dec("0.1"))?;
        tx.set("res.currency", usd, "rounding", dec("0.01"))?;
        invoice(tx, Kind::SaleInvoice, "100")?;
        for (code, step) in [("USD", "1"), ("KRW", "0.01")] {
            let used = currency(tx, code)?;
            let changed = tx.attempt(|tx| tx.set("res.currency", used, "rounding", dec(step)));
            assert_eq!(
                refusal(changed),
                "전기된 전표가 있는 통화의 '반올림 단위'는 바꿀 수 없습니다.",
                "{code}"
            );
        }
        Ok(())
    })
}

/// Each part is worth half a won or less, so the books see only every other one.
#[test]
fn parts_that_are_worth_nothing_still_pay() -> Res<()> {
    run(|tx| {
        let cheap = currency(tx, "USD")?;
        tx.set("res.currency", cheap, "active", true)?;
        rate(tx, "USD", "2026-11-01", "0.09")?;
        let partner = partner(tx, "Alder Trading")?;
        let zero = tax(tx, "sale_zero")?;
        let vals = vals! {
            "partner_id" => partner, "invoice_date" => day("2026-11-10"), "currency_id" => cheap,
        };
        let items = vec![item("Paper", "1", "100").set("tax_ids", vec![zero])];
        let id = app_account::invoice::create(tx, Kind::SaleInvoice, vals, items)?;
        app_account::entry::post(tx, &[id])?;
        assert_eq!(tx.dec(MODEL, id, "book_total")?, dec("9"));
        for _ in 0..20 {
            pay(
                tx,
                &[id],
                vals! { "date" => day("2026-11-20"), "amount" => 5 },
            )?;
        }
        assert_eq!(standing(tx, id)?.3, "paid");
        assert_eq!(balance(tx, "1110")?, Dec::ZERO);
        let own = field("is_exchange").eq(false);
        for made in tx.search(matching::MODEL, own)? {
            matching::undo(tx, &[made])?;
        }
        assert_eq!(standing(tx, id)?.2, "100");
        let line = receivable(tx, id)?;
        assert_eq!(tx.dec(LINE, line, "residual")?, dec("9"));
        Ok(())
    })
}

#[test]
fn a_payment_of_a_closed_month_is_taken_back_later() -> Res<()> {
    run(|tx| {
        let id = invoice(tx, Kind::SaleInvoice, "100")?;
        let paid = pay(tx, &[id], vals! { "date" => day("2026-12-10") })?;
        let settings = tx.search("account.settings", Domain::All)?;
        tx.write(
            "account.settings",
            &settings,
            vals! { "lock_date" => day("2026-12-15") },
        )?;
        let before = tx.count(MODEL, field("date").le(day("2026-12-15")))?;
        let entry = tx.link("account.payment", paid, "move_id")?.unwrap();
        tx.run_action(MODEL, "reverse", &[entry], &vals! {})?;
        assert_eq!(
            tx.count(MODEL, field("date").le(day("2026-12-15")))?,
            before
        );
        assert_eq!(balance(tx, "7020")?, Dec::ZERO);
        Ok(())
    })
}
