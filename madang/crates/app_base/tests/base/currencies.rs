use crate::setup::{currency, day, dec, empty, rate, refusal};
use app_base::currency::{convert, convert_all, rate as rate_on};
use mbase::{Dec, Res};
use mkernel::*;

#[test]
fn an_amount_becomes_a_multiple_of_the_smallest_one() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        rate(tx, "USD", "2026-12-01", "1380.5")?;
        rate(tx, "JPY", "2026-12-01", "920.55")?;
        let (won, dollar, yen) = (
            currency(tx, "KRW")?,
            currency(tx, "USD")?,
            currency(tx, "JPY")?,
        );
        let date = day("2026-12-24")?;
        // The yen is quoted for 100. From dollars to yen it goes 19.99 · 1380.5 · 100 / 920.55 = 2,997.778.
        for (amount, from, to, expected) in [
            ("19.99", dollar, won, "27596"),
            ("10000", won, dollar, "7.24"),
            ("12345", yen, won, "113642"),
            ("19.99", dollar, yen, "2998"),
            ("0", dollar, won, "0"),
            ("-19.99", dollar, won, "-27596"),
            ("1234.5", won, won, "1235"),
        ] {
            let found = convert(tx, dec(amount)?, from, to, date)?;
            assert_eq!(found, dec(expected)?, "{amount} from {from} to {to}");
        }
        Ok(())
    })?;
    db.audit()
}

#[test]
fn converted_lines_add_up_to_the_converted_sum() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        rate(tx, "USD", "2026-12-01", "1380.5")?;
        let (won, dollar) = (currency(tx, "KRW")?, currency(tx, "USD")?);
        let date = day("2026-12-24")?;
        let lines = [dec("0.01")?, dec("0.01")?, dec("0.01")?];
        let parts = convert_all(tx, &lines, dollar, won, date)?;
        let whole = convert(tx, Dec::sum(&lines)?, dollar, won, date)?;
        assert_eq!(Dec::sum(&parts)?, whole);
        Ok(())
    })
}

#[test]
fn a_rate_counts_from_its_own_day_on() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        rate(tx, "USD", "2026-12-01", "1300")?;
        rate(tx, "USD", "2026-12-10", "1400")?;
        let dollar = currency(tx, "USD")?;
        for (date, expected) in [
            // Before all of them only the earliest is left.
            ("2020-01-01", "1300"),
            ("2026-12-01", "1300"),
            ("2026-12-09", "1300"),
            ("2026-12-10", "1400"),
            ("2030-01-01", "1400"),
        ] {
            let found = rate_on(tx, dollar, day(date)?)?;
            assert_eq!(found.value, dec(expected)?, "{date}");
        }
        Ok(())
    })
}

#[test]
fn the_rate_of_tomorrow_is_not_yet_the_last_one() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        rate(tx, "USD", "2026-12-24", "1380.5")?;
        rate(tx, "USD", "2026-12-25", "1500")?;
        let dollar = currency(tx, "USD")?;
        let shown = tx.text("res.currency", dollar, "rate_text")?;
        assert_eq!(shown, "1 USD = 1,380.5 KRW (2026-12-24)");
        Ok(())
    })
}

#[test]
fn without_a_rate_nothing_is_converted() -> Res<()> {
    let mut db = empty()?;
    let missing = db.run(&Ctx::system(), |tx| {
        let (won, dollar) = (currency(tx, "KRW")?, currency(tx, "USD")?);
        let date = tx.today();
        convert(tx, Dec::ONE, dollar, won, date)
    });
    assert!(refusal(missing).contains("USD 환율이 없습니다"));
    Ok(())
}

#[test]
fn a_rate_is_positive_and_the_only_one_of_its_day() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| rate(tx, "USD", "2026-12-01", "1380"))?;
    let again = db.run(&Ctx::system(), |tx| rate(tx, "USD", "2026-12-01", "1390"));
    assert!(refusal(again).contains("이미 있습니다"));
    for value in ["0", "-1380"] {
        let wrong = db.run(&Ctx::system(), |tx| rate(tx, "EUR", "2026-12-01", value));
        assert!(refusal(wrong).contains("0보다"));
    }
    let own = db.run(&Ctx::system(), |tx| rate(tx, "KRW", "2026-12-01", "1"));
    assert!(refusal(own).contains("회사 통화"));
    for step in ["0", "-1"] {
        let step = dec(step)?;
        let wrong = db.run(&Ctx::system(), |tx| {
            let won = currency(tx, "KRW")?;
            tx.set("res.currency", won, "rounding", step)
        });
        assert!(refusal(wrong).contains("반올림 단위"));
    }
    db.audit()
}

#[test]
fn each_company_has_its_own_rates() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        rate(tx, "USD", "2026-12-01", "1380")?;
        let vals = vals! { "name" => "다른 회사", "currency_id" => currency(tx, "KRW")? };
        let other = tx.create("res.company", vals)?;
        let dollar = currency(tx, "USD")?;
        let date = day("2026-12-24")?;
        let missing = tx.in_company(Some(other), |tx| tx.attempt(|tx| rate_on(tx, dollar, date)));
        assert!(refusal(missing).contains("환율이 없습니다"));
        Ok(())
    })
}

#[test]
fn an_odd_rate_is_pointed_out_while_typing() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        rate(tx, "JPY", "2026-12-01", "920")?;
        let yen = currency(tx, "JPY")?;
        for (value, is_odd) in [("930", false), ("9.3", true), ("1200", true)] {
            let edits = vals! { "currency_id" => yen, "date" => day("2026-12-24")? };
            let change = vals! { "value" => dec(value)? };
            let draft = tx.draft("res.currency.rate", None, edits, change, &["value"])?;
            assert_eq!(!draft.notices.is_empty(), is_odd, "{value}");
        }
        Ok(())
    })
}

#[test]
fn a_code_in_small_letters_is_corrected() -> Res<()> {
    let mut db = empty()?;
    let made = db.run(&Ctx::system(), |tx| {
        tx.create("res.currency", vals! { "name" => " nok " })
    })?;
    let code = |tx: &mut Tx| tx.text("res.currency", made, "name");
    assert_eq!(db.run(&Ctx::system(), code)?, "NOK");
    db.run(&Ctx::system(), |tx| {
        tx.set("res.currency", made, "name", "sek")
    })?;
    assert_eq!(db.run(&Ctx::system(), code)?, "SEK");
    for (name, reason) in [
        ("usd", "'코드'가 같은"),
        ("us", "'코드'는"),
        ("원화", "'코드'는"),
    ] {
        let wrong = db.run(&Ctx::system(), |tx| {
            tx.set("res.currency", made, "name", name)
        });
        assert!(refusal(wrong).starts_with(reason), "{name}");
    }
    db.audit()
}
