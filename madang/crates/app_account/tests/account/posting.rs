use crate::setup::*;
use app_account::entry::{self, Kind, LINE, MODEL};
use app_account::{account as accounts, journal as journals, settings};
use mbase::crypto::{sha256, to_hex};
use mbase::{Date, Dec, Res};
use mkernel::*;

#[test]
fn an_invoice_becomes_an_entry() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let items = vec![item("책상", "3", "12000"), item("배송", "1", "5005")];
        let id = draft(tx, Kind::SaleInvoice, partner, "2026-12-01", items)?;
        assert_eq!(tx.text(MODEL, id, "label")?, "가온상사 초안");
        entry::post(tx, &[id])?;
        let wanted = [
            ("4010", "0", "36000"),
            ("4010", "0", "5005"),
            ("2050", "0", "4101"),
            ("1110", "45106", "0"),
        ];
        assert_eq!(ledger(tx, id)?, lines(&wanted));
        let (number, state, open, paid) = standing(tx, id)?;
        assert_eq!(
            (number.as_str(), state.as_str()),
            ("SI/2026/00001", "posted")
        );
        assert_eq!((open.as_str(), paid.as_str()), ("45106", "not_paid"));
        Ok(())
    })
}

#[test]
fn the_screens_are_declared_without_a_mistake() -> Res<()> {
    mui::testing::open(MODULES)?;
    Ok(())
}

/// Sections and notes stand on the invoice, and mean nothing to the ledger.
#[test]
fn words_between_the_items_have_no_amount() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let items = vec![
            vals! { "kind" => "section", "name" => "10월" },
            item("책상", "1", "10000"),
            vals! { "kind" => "note", "name" => "문 앞에 두십시오." },
        ];
        let id = draft(tx, Kind::SaleInvoice, partner, "2026-12-01", items)?;
        entry::post(tx, &[id])?;
        assert_eq!(tx.links(MODEL, id, "line_ids")?.len(), 5);
        assert_eq!(tx.dec(MODEL, id, "total")?, dec("11000"));
        Ok(())
    })
}

#[test]
fn what_is_missing_is_named_before_anything_is_posted() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let owed = account(tx, "1110")?;
        let mut refused = |kind: Kind, vals: Vals, items: Vec<Vals>| -> Res<String> {
            let id = app_account::invoice::create(tx, kind, vals, items)?;
            let words = refusal(tx.attempt(|tx| entry::post(tx, &[id])));
            assert_eq!(tx.text(MODEL, id, "state")?, "draft");
            assert_eq!(tx.text(MODEL, id, "name")?, "");
            Ok(words)
        };
        let one = || vec![item("책상", "1", "100")];
        let own = || vals! { "partner_id" => partner };
        assert!(refused(Kind::SaleInvoice, vals! {}, one())?.starts_with("'거래처'"));
        assert!(refused(Kind::PurchaseBill, own(), one())?.starts_with("'작성일'"));
        assert!(refused(Kind::SaleInvoice, own(), vec![])?.starts_with("'품목'"));
        let less = vec![item("책상", "-1", "100")];
        assert!(refused(Kind::SaleInvoice, own(), less)?.contains("매출 환불"));
        let wrong = vec![item("책상", "1", "100").set("account_id", owed)];
        assert!(refused(Kind::SaleInvoice, own(), wrong)?.contains("1110 외상매출금"));
        Ok(())
    })
}

/// Somebody writes a draft and thinks better of it at once. Nobody has asked for its day in between.
#[test]
fn a_draft_can_be_given_up_in_the_same_breath() -> Res<()> {
    for kind in [Kind::SaleInvoice, Kind::PurchaseBill, Kind::Entry] {
        for action in ["cancel", "post"] {
            let mut db = books()?;
            db.run(&Ctx::system(), |tx| {
                let partner = partner(tx, "가온상사")?;
                let id = if kind == Kind::Entry {
                    let (cash, food) = (account(tx, "1010")?, account(tx, "6030")?);
                    let rows = vec![
                        vals! { "account_id" => food, "debit" => dec("5") },
                        vals! { "account_id" => cash, "credit" => dec("5") },
                    ];
                    entry::create(tx, vals! {}, rows)?
                } else {
                    draft(
                        tx,
                        kind,
                        partner,
                        "2026-11-01",
                        vec![item("책상", "1", "9")],
                    )?
                };
                tx.run_action(MODEL, action, &[id], &vals! {})?;
                if action == "cancel" {
                    tx.run_action(MODEL, "reset", &[id], &vals! {})?;
                    tx.run_action(MODEL, "cancel", &[id], &vals! {})?;
                }
                if kind != Kind::Entry {
                    assert_eq!(tx.dec(MODEL, id, "total")?, dec("10"));
                    assert_eq!(tx.link(MODEL, id, "commercial_id")?, Some(partner));
                    assert_eq!(tx.date(MODEL, id, "due")?, Some(day("2026-11-01")));
                }
                Ok(())
            })?;
            db.audit()?;
        }
    }
    Ok(())
}

/// Sold today, unless somebody says otherwise. A bill has the day that is written on it.
#[test]
fn an_invoice_without_a_day_is_from_today() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let vals = vals! { "partner_id" => partner };
        let items = vec![item("책상", "1", "100")];
        let id = app_account::invoice::create(tx, Kind::SaleInvoice, vals, items)?;
        entry::post(tx, &[id])?;
        assert_eq!(tx.date(MODEL, id, "invoice_date")?, Some(tx.today()));
        assert_eq!(tx.date(MODEL, id, "due")?, Some(tx.today()));
        Ok(())
    })
}

#[test]
fn a_general_entry_has_to_balance() -> Res<()> {
    run(|tx| {
        let (cash, food) = (account(tx, "1010")?, account(tx, "6030")?);
        let rows = |debit: &str| {
            vec![
                vals! { "account_id" => food, "debit" => dec(debit) },
                vals! { "account_id" => cash, "credit" => dec("5000") },
            ]
        };
        let short = entry::create(tx, vals! {}, rows("4999"))?;
        assert_eq!(tx.dec(MODEL, short, "gap")?, dec("-1"));
        let words = refusal(tx.attempt(|tx| entry::post(tx, &[short])));
        assert!(words.contains("차변"), "{words}");
        let whole = entry::create_posted(tx, vals! {}, rows("5000"))?;
        assert_eq!(tx.text(MODEL, whole, "name")?, "GJ/2026/00001");
        let one = vec![vals! { "account_id" => cash }];
        let one = entry::create(tx, vals! {}, one)?;
        assert!(refusal(tx.attempt(|tx| entry::post(tx, &[one]))).contains("둘 이상"));
        // Who owes it has to be known.
        let owed = account(tx, "1110")?;
        let rows = vec![
            vals! { "account_id" => owed, "debit" => dec("10") },
            vals! { "account_id" => cash, "credit" => dec("10") },
        ];
        let nobody = entry::create(tx, vals! {}, rows)?;
        assert!(refusal(tx.attempt(|tx| entry::post(tx, &[nobody]))).contains("거래처"));
        Ok(())
    })
}

#[test]
fn a_number_is_given_once_and_kept() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let first = posted(tx, Kind::SaleInvoice, partner, "2026-11-01", "100")?;
        let second = posted(tx, Kind::SaleInvoice, partner, "2026-11-02", "100")?;
        tx.run_action(MODEL, "reset", &[first], &vals! {})?;
        assert_eq!(tx.text(MODEL, first, "seal")?, "");
        assert!(refusal(tx.attempt(|tx| tx.delete(MODEL, &[first]))).contains("SI/2026/00001"));
        // It belongs to its year.
        let moved = tx.attempt(|tx| tx.set(MODEL, first, "date", day("2027-01-02")));
        assert!(refusal(moved).contains("SI/2026/00001"));
        tx.set(MODEL, first, "date", day("2026-11-05"))?;
        entry::post(tx, &[first])?;
        assert_eq!(tx.text(MODEL, first, "name")?, "SI/2026/00001");
        let third = posted(tx, Kind::SaleInvoice, partner, "2025-12-31", "100")?;
        assert_eq!(tx.text(MODEL, third, "name")?, "SI/2025/00001");
        // A cancelled one keeps its place, so nobody wonders where it went.
        tx.run_action(MODEL, "reset", &[second], &vals! {})?;
        tx.run_action(MODEL, "cancel", &[second], &vals! {})?;
        let next = posted(tx, Kind::SaleInvoice, partner, "2026-11-09", "100")?;
        assert_eq!(tx.text(MODEL, next, "name")?, "SI/2026/00003");
        // Refunds count for themselves.
        let refund = posted(tx, Kind::SaleRefund, partner, "2026-11-09", "100")?;
        assert_eq!(tx.text(MODEL, refund, "name")?, "SR/2026/00001");
        Ok(())
    })
}

#[test]
fn a_failed_posting_uses_no_number() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let good = draft(
            tx,
            Kind::SaleInvoice,
            partner,
            "2026-11-01",
            vec![item("책상", "1", "100")],
        )?;
        let bad = draft(tx, Kind::SaleInvoice, partner, "2026-11-02", vec![])?;
        assert!(refusal(tx.attempt(|tx| entry::post(tx, &[good, bad]))).contains("품목"));
        assert_eq!(tx.text(MODEL, good, "state")?, "draft");
        entry::post(tx, &[good])?;
        assert_eq!(tx.text(MODEL, good, "name")?, "SI/2026/00001");
        Ok(())
    })
}

/// Numbers follow the days, whatever the order in which somebody has ticked the drafts.
#[test]
fn drafts_that_are_posted_together_are_numbered_by_their_days() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let mut ids = Vec::new();
        for date in ["2026-11-20", "2026-11-03", "2026-11-11"] {
            ids.push(draft(
                tx,
                Kind::SaleInvoice,
                partner,
                date,
                vec![item("책상", "1", "100")],
            )?);
        }
        entry::post(tx, &ids)?;
        let mut names = Vec::new();
        for id in ids {
            names.push(tx.text(MODEL, id, "name")?);
        }
        assert_eq!(names, ["SI/2026/00003", "SI/2026/00001", "SI/2026/00002"]);
        Ok(())
    })
}

#[test]
fn a_journal_can_count_by_months() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let sales = journal(tx, "SI")?;
        tx.set(journals::MODEL, sales, "restart", "month")?;
        let first = posted(tx, Kind::SaleInvoice, partner, "2026-11-30", "100")?;
        let second = posted(tx, Kind::SaleInvoice, partner, "2026-12-01", "100")?;
        assert_eq!(tx.text(MODEL, first, "name")?, "SI/2026/11/0001");
        assert_eq!(tx.text(MODEL, second, "name")?, "SI/2026/12/0001");
        let result = tx.attempt(|tx| tx.set(journals::MODEL, sales, "restart", "year"));
        assert!(refusal(result).contains("새 분개장"));
        let result = tx.attempt(|tx| tx.set(journals::MODEL, sales, "code", "XX"));
        assert!(refusal(result).contains("새 분개장"));
        Ok(())
    })
}

#[test]
fn two_journals_never_share_a_code() -> Res<()> {
    run(|tx| {
        let vals = vals! { "name" => "매출 2", "type" => "sale", "code" => "SR" };
        let words = refusal(tx.attempt(|tx| tx.create(journals::MODEL, vals)));
        assert_eq!(
            words,
            "머리말 'SR'은(는) 분개장 '매출'이(가) 쓰고 있습니다."
        );
        Ok(())
    })
}

#[test]
fn a_closed_period_takes_nothing_and_gives_nothing_back() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let before = posted(tx, Kind::SaleInvoice, partner, "2026-10-31", "100")?;
        let company = tx.company().unwrap();
        let own = settings::of(tx, company)?;
        tx.set(settings::MODEL, own, "lock_date", day("2026-10-31"))?;
        let late = draft(
            tx,
            Kind::SaleInvoice,
            partner,
            "2026-10-31",
            vec![item("책상", "1", "100")],
        )?;
        let words = refusal(tx.attempt(|tx| entry::post(tx, &[late])));
        assert_eq!(
            words,
            "2026년 10월 31일은(는) 마감된 기간입니다. 쓸 수 있는 가장 이른 날짜는 2026년 11월 1일입니다."
        );
        let result = tx.attempt(|tx| tx.run_action(MODEL, "reset", &[before], &vals! {}));
        assert!(refusal(result).contains("마감된"));
        // It can still be paid and refunded in the open period.
        pay(
            tx,
            &[before],
            vals! { "date" => day("2026-11-01"), "amount" => dec("10") },
        )?;
        tx.set(MODEL, late, "date", day("2026-11-01"))?;
        entry::post(tx, &[late])?;
        // This one can be opened again.
        tx.set(settings::MODEL, own, "lock_date", Value::Null)?;
        let other = posted(tx, Kind::SaleInvoice, partner, "2026-10-30", "100")?;
        tx.run_action(MODEL, "reset", &[other], &vals! {})?;
        Ok(())
    })
}

#[test]
fn what_is_closed_for_good_stays_closed() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let company = tx.company().unwrap();
        let own = settings::of(tx, company)?;
        let close = |tx: &mut Tx, date: Value| {
            tx.attempt(|tx| tx.set(settings::MODEL, own, "hard_lock_date", date))
        };
        let id = draft(
            tx,
            Kind::SaleInvoice,
            partner,
            "2026-10-31",
            vec![item("책상", "1", "100")],
        )?;
        let words = refusal(close(tx, Value::from(day("2026-11-30"))));
        assert!(words.contains("초안이 1건"), "{words}");
        entry::post(tx, &[id])?;
        close(tx, Value::from(day("2026-11-30")))?;
        for earlier in [Value::Null, Value::from(day("2026-11-29"))] {
            assert!(refusal(close(tx, earlier)).contains("앞당기거나"));
        }
        assert!(refusal(close(tx, Value::from(day("2027-01-01")))).contains("오늘까지만"));
        close(tx, Value::from(day("2026-12-01")))?;
        assert_eq!(settings::earliest(tx, company)?, Some(day("2026-12-02")));
        Ok(())
    })
}

/// Also our own code can't change what is posted.
#[test]
fn a_posted_entry_is_sealed() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let id = posted(tx, Kind::SaleInvoice, partner, "2026-11-01", "1000")?;
        let line = receivable(tx, id)?;
        let sales = account(tx, "4020")?;
        let term = tx.xid("account.term/days_30")?;
        for (model, record, name, value) in [
            (MODEL, id, "due", Value::from(day("2027-01-01"))),
            (MODEL, id, "term_id", Value::Ref(term)),
            (MODEL, id, "invoice_date", Value::from(day("2026-10-01"))),
            (LINE, line, "debit", Value::from(dec("1101"))),
            (LINE, line, "due", Value::from(day("2027-01-01"))),
            (LINE, line, "account_id", Value::Ref(sales)),
            (MODEL, id, "date", Value::from(day("2026-11-02"))),
            (MODEL, id, "name", Value::from("SI/2026/00009")),
            (MODEL, id, "state", Value::from("draft")),
        ] {
            let result = tx.attempt(|tx| tx.set(model, record, name, value));
            let words = refusal(result);
            assert!(words.contains("고칠 수 없습니다"), "{name}: {words}");
        }
        let item = tx.links(MODEL, id, "item_ids")?[0];
        let result = tx.attempt(|tx| tx.set(LINE, item, "quantity", dec("2")));
        assert!(refusal(result).contains("고칠 수 없습니다"));
        // Words may be added later.
        tx.set(MODEL, id, "note", "전화로 확인함")
    })
}

/// The first version of the seal covered neither the term nor the due date. Its entries stay as good as they were.
#[test]
fn a_seal_of_the_first_version_still_holds() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let id = posted(tx, Kind::SaleInvoice, partner, "2026-11-01", "1000")?;
        let head = [
            "name",
            "date",
            "kind",
            "journal_id",
            "company_id",
            "partner_id",
            "currency_id",
            "untaxed",
            "tax",
            "total",
        ];
        let line = [
            "kind",
            "account_id",
            "partner_id",
            "debit",
            "credit",
            "currency_id",
            "amount_currency",
            "due",
            "tax_id",
            "tax_base",
            "item_of",
            "product_id",
            "quantity",
            "unit_id",
            "unit_price",
            "discount",
            "tax_ids",
            "untaxed",
            "tax",
            "total",
        ];
        let mut text = described(tx, MODEL, id, &head)?;
        let mut lines = tx.links(MODEL, id, "line_ids")?;
        lines.sort();
        for own in lines {
            text.push_str(&described(tx, LINE, own, &line)?);
        }
        let old = to_hex(&sha256(text.as_bytes()));
        tx.attempt(|tx| tx.set(MODEL, id, "seal", old))?;
        let due = receivable(tx, id)?;
        let result = tx.attempt(|tx| tx.set(LINE, due, "debit", dec("1")));
        assert!(refusal(result).contains("고칠 수 없습니다"));
        tx.run_action(MODEL, "reset", &[id], &vals! {})?;
        entry::post(tx, &[id])
    })
}

fn described(tx: &mut Tx, model: &str, id: i64, names: &[&str]) -> Res<String> {
    let mut text = id.to_string();
    for name in names {
        let value = match tx.get(model, id, name)? {
            Value::Null => String::new(),
            Value::Dec(value) => value.to_string(),
            Value::Text(value) => value,
            Value::Date(value) => value.to_string(),
            Value::Ref(id) => id.to_string(),
            Value::Refs(ids) => ids.iter().map(i64::to_string).collect::<Vec<_>>().join(","),
            other => panic!("{name}: {other:?}"),
        };
        text.push_str(&format!("|{name}={value}"));
    }
    text.push('\n');
    Ok(text)
}

/// A new name or a new rate of a tax changes no document of the past.
#[test]
fn what_is_posted_does_not_follow_later_changes() -> Res<()> {
    run(|tx| {
        let company = partner(tx, "가온상사")?;
        let contact = vals! { "name" => "차가온", "type" => "contact", "parent_id" => company };
        let contact = tx.create("res.partner", contact)?;
        let id = posted(tx, Kind::SaleInvoice, contact, "2026-11-01", "1000")?;
        assert_eq!(tx.link(MODEL, id, "commercial_id")?, Some(company));
        let line = receivable(tx, id)?;
        assert_eq!(tx.link(LINE, line, "partner_id")?, Some(company));
        let other = partner(tx, "나래물산")?;
        tx.set("res.partner", contact, "parent_id", other)?;
        assert_eq!(tx.link(MODEL, id, "commercial_id")?, Some(company));
        let result = tx.attempt(|tx| tx.set("res.partner", company, "parent_id", other));
        assert!(refusal(result).contains("전표가 있는 거래처"));
        let standard = tax(tx, "sale_standard")?;
        let result = tx.attempt(|tx| tx.set("account.tax", standard, "amount", dec("12")));
        assert!(refusal(result).contains("SI/2026/00001"));
        tx.set("account.tax", standard, "active", false)?;
        let owed = account(tx, "1110")?;
        let result = tx.attempt(|tx| tx.set(accounts::MODEL, owed, "type", "current_asset"));
        assert!(refusal(result).contains("유형과 통화"));
        Ok(())
    })
}

#[test]
fn the_same_bill_twice_is_noticed() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let first = posted(tx, Kind::PurchaseBill, partner, "2026-11-01", "1000")?;
        tx.set(MODEL, first, "ref", "A-17")?;
        let second = draft(
            tx,
            Kind::PurchaseBill,
            partner,
            "2026-11-01",
            vec![item("종이", "1", "9")],
        )?;
        assert!(!tx.flag(MODEL, second, "has_same_ref")?);
        tx.set(MODEL, second, "ref", "A-17")?;
        assert!(tx.flag(MODEL, second, "has_same_ref")?);
        Ok(())
    })
}

#[test]
fn terms_say_when_it_is_due() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let from = "2026-11-10";
        for (key, wanted) in [
            ("now", "2026-11-10"),
            ("days_30", "2026-12-10"),
            ("next_month_end", "2026-12-31"),
            ("next_month_10", "2026-12-10"),
            ("split", "2026-12-10"),
        ] {
            let term = tx.xid(&format!("account.term/{key}"))?;
            tx.set("res.partner", partner, "payment_term_id", term)?;
            let id = draft(
                tx,
                Kind::SaleInvoice,
                partner,
                from,
                vec![item("책상", "1", "1000")],
            )?;
            assert_eq!(tx.date(MODEL, id, "due")?, Some(day(wanted)), "{key}");
            entry::post(tx, &[id])?;
            let due = field("move_id").eq(id).and(field("kind").eq("due"));
            let due = tx.search(LINE, due)?;
            assert_eq!(due.len(), if key == "split" { 2 } else { 1 });
            assert_eq!(tx.sum(LINE, &due, "debit")?, dec("1100"));
        }
        Ok(())
    })
}

#[test]
fn a_company_that_comes_later_has_its_own_books() -> Res<()> {
    run(|tx| {
        let second = tx.create("res.company", vals! { "name" => "둘째가게" })?;
        let partner = partner(tx, "가온상사")?;
        posted(tx, Kind::SaleInvoice, partner, "2026-11-01", "1000")?;
        let id = tx.in_company(Some(second), |tx| {
            posted(tx, Kind::SaleInvoice, partner, "2026-11-01", "500")
        })?;
        // Both count from one.
        assert_eq!(tx.text(MODEL, id, "name")?, "SI/2026/00001");
        assert_eq!(tx.link(MODEL, id, "company_id")?, Some(second));
        assert_eq!(tx.dec("res.partner", partner, "receivable")?, dec("1100"));
        tx.in_company(Some(second), |tx| {
            assert_eq!(tx.dec("res.partner", partner, "receivable")?, dec("550"));
            Ok(())
        })?;
        let usd = currency(tx, "USD")?;
        let result = tx.attempt(|tx| tx.set("res.company", second, "currency_id", usd));
        assert!(refusal(result).contains("통화"));
        Ok(())
    })
}

#[test]
fn an_invoice_of_nothing_is_paid_at_once() -> Res<()> {
    run(|tx| {
        let partner = partner(tx, "가온상사")?;
        let items = vec![item("견본", "1", "100").set("discount", dec("100"))];
        let id = draft(tx, Kind::SaleInvoice, partner, "2026-11-01", items)?;
        entry::post(tx, &[id])?;
        assert_eq!(standing(tx, id)?.3, "paid");
        assert_eq!(tx.dec(MODEL, id, "total")?, Dec::ZERO);
        Ok(())
    })
}

#[test]
fn the_fiscal_year_may_begin_in_any_month() -> Res<()> {
    run(|tx| {
        let company = tx.company().unwrap();
        let own = settings::of(tx, company)?;
        tx.set(settings::MODEL, own, "fiscal_month", 4)?;
        let start = |tx: &mut Tx, date: &str| -> Res<Date> {
            settings::fiscal_start(tx, company, day(date))
        };
        assert_eq!(start(tx, "2026-03-31")?, day("2025-04-01"));
        assert_eq!(start(tx, "2026-04-01")?, day("2026-04-01"));
        Ok(())
    })
}
