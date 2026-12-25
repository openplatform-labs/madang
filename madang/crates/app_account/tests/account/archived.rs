//! What is archived is for nothing new. What was made with it can always be taken back.

use crate::setup::*;
use app_account::entry::{self, Kind, LINE, MODEL};
use app_account::tax::MODEL as TAX;
use app_account::{account as accounts, invoice, journal as journals, matching, payment, settings};
use mbase::{Dec, Res};
use mkernel::*;

fn archive(tx: &mut Tx, model: &str, ids: &[i64]) -> Res<()> {
    tx.write(model, ids, vals! { "active" => false })
}

fn new_refused(tx: &mut Tx, kind: Kind, items: Vec<Vals>) -> Res<String> {
    let partner = partner(tx, "나래물산")?;
    let id = draft(tx, kind, partner, "2026-12-01", items)?;
    Ok(refusal(tx.attempt(|tx| entry::post(tx, &[id]))))
}

#[test]
fn a_new_document_takes_no_archived_tax() -> Res<()> {
    run(|tx| {
        let (own, shared) = (tax(tx, "sale_standard")?, tax(tx, "purchase_standard")?);
        let bundle = tax(tx, "sale_zero")?;
        let bundle = tx.copy(TAX, bundle, vals! { "name" => "둘 다" })?;
        let vals = vals! { "kind" => "group", "member_ids" => vec![own] };
        tx.write(TAX, &[bundle], vals.set("account_id", Value::Null))?;
        archive(tx, TAX, &[own, shared])?;
        for (kind, tax) in [
            (Kind::SaleInvoice, own),
            (Kind::SaleRefund, own),
            (Kind::PurchaseBill, shared),
            // The bundle is in use, a part of it isn't.
            (Kind::SaleInvoice, bundle),
        ] {
            let items = vec![item("책상", "1", "100").set("tax_ids", vec![tax])];
            let words = new_refused(tx, kind, items)?;
            assert!(words.contains("보관한 세금"), "{words}");
            let shown = if tax == bundle { own } else { tax };
            let name = tx.text(TAX, shown, "name")?;
            assert!(words.contains(&name), "{words}");
            assert!(words.contains("'세금'"), "the way out: {words}");
        }
        let items = vec![item("책상", "1", "100").set("tax_ids", Vec::<i64>::new())];
        let words = new_refused(tx, Kind::SaleInvoice, items)?;
        assert!(words.starts_with("not refused"), "{words}");
        Ok(())
    })
}

#[test]
fn an_entry_by_hand_takes_no_archived_tax() -> Res<()> {
    run(|tx| {
        let (cash, owed) = (account(tx, "1010")?, account(tx, "2050")?);
        let vat = tax(tx, "sale_standard")?;
        archive(tx, TAX, &[vat])?;
        let rows = vec![
            vals! { "account_id" => cash, "debit" => dec("5") },
            vals! { "account_id" => owed, "credit" => dec("5"), "tax_id" => vat },
        ];
        let result = tx.attempt(|tx| entry::create_posted(tx, vals! {}, rows));
        let words = refusal(result);
        assert!(words.contains("보관한 세금"), "{words}");
        Ok(())
    })
}

/// Everything that an old document was made with is gone by now.
fn put_all_away(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let mut found: [Vec<i64>; 5] = Default::default();
    for id in ids {
        for line in tx.links(MODEL, *id, "line_ids")? {
            found[0].extend(tx.link(LINE, line, "account_id")?);
            found[1].extend(tx.links(LINE, line, "tax_ids")?);
            found[2].extend(tx.link(LINE, line, "product_id")?);
        }
        found[3].extend(tx.link(MODEL, *id, "partner_id")?);
        found[4].extend(tx.link(MODEL, *id, "journal_id")?);
    }
    let models = [accounts::MODEL, TAX, "product.product", "res.partner"];
    for (model, ids) in models.iter().chain(&[journals::MODEL]).zip(&found) {
        assert!(!ids.is_empty(), "no {model}");
        archive(tx, model, ids)?;
    }
    Ok(())
}

fn old(tx: &mut Tx, kind: Kind) -> Res<i64> {
    let partner = partner(tx, "가온상사")?;
    let product = vals! { "name" => "도화지", "type" => "goods" };
    let product = tx.create("product.product", product)?;
    // Three times the tax of 1.5 is more than that of 15, so a last part has a remainder to make up.
    let items = vec![item("", "3", "15").set("product_id", product)];
    let id = draft(tx, kind, partner, "2026-11-01", items)?;
    entry::post(tx, &[id])?;
    Ok(id)
}

fn reverse(tx: &mut Tx, id: i64, args: Vals) -> Res<i64> {
    match tx.run_action(MODEL, "reverse", &[id], &args)? {
        Outcome::Open { id, .. } => Ok(id),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_old_document_is_refunded_with_what_it_had() -> Res<()> {
    for kind in [Kind::SaleInvoice, Kind::PurchaseBill] {
        let mut db = books()?;
        db.run(&Ctx::system(), |tx| {
            let id = old(tx, kind)?;
            put_all_away(tx, &[id])?;
            let item = invoice::refundable(tx, id)?[0].0;
            let row = Cmd::Create(vals! { "id" => item, "quantity" => dec("1") });
            for part in 0..3 {
                let args = vals! { "rows" => vec![row.clone()] };
                let mode = if part == 1 { "draft" } else { "now" };
                let refund = reverse(tx, id, args.set("mode", mode))?;
                if part == 1 {
                    entry::post(tx, &[refund])?;
                }
                assert_eq!(tx.text(MODEL, refund, "state")?, "posted");
            }
            // Also to the last won, which is no part of the tax.
            assert_eq!(standing(tx, id)?.3, "reversed");
            let mut sums = std::collections::BTreeMap::new();
            let posted = tx.search(LINE, field("state").eq("posted"))?;
            for line in posted {
                let code = tx.text(LINE, line, "account_id.code")?;
                let sum = sums.entry(code).or_insert(Dec::ZERO);
                *sum = sum.add(tx.dec(LINE, line, "balance")?)?;
            }
            assert_eq!(sums.len(), 3, "the same accounts: {sums:?}");
            assert!(sums.values().all(|sum| *sum <= Dec::ONE), "{sums:?}");
            Ok(())
        })?;
        db.audit()?;
    }
    Ok(())
}

/// The company keeps its claims on another account now. The old invoice is settled where it stands.
#[test]
fn a_refund_goes_to_the_account_of_its_invoice() -> Res<()> {
    run(|tx| {
        let id = old(tx, Kind::SaleInvoice)?;
        let owed = account(tx, "1110")?;
        let other = tx.copy(accounts::MODEL, owed, vals! { "code" => "1119" })?;
        let company = tx.company().unwrap();
        let settings = settings::of(tx, company)?;
        tx.set(settings::MODEL, settings, "receivable_id", other)?;
        archive(tx, accounts::MODEL, &[owed])?;
        let refund = reverse(tx, id, vals! {})?;
        assert_eq!(standing(tx, id)?.3, "reversed");
        assert_eq!(standing(tx, refund)?.2, "0");
        let next = old(tx, Kind::SaleInvoice)?;
        let line = receivable(tx, next)?;
        assert_eq!(tx.link(LINE, line, "account_id")?, Some(other));
        Ok(())
    })
}

/// A refund of the old document may take the old things. Something new on it may not take others.
#[test]
fn a_refund_brings_nothing_archived_that_the_invoice_did_not_have() -> Res<()> {
    run(|tx| {
        let id = old(tx, Kind::SaleInvoice)?;
        let (vat, other) = (tax(tx, "sale_included")?, account(tx, "4020")?);
        archive(tx, TAX, &[vat])?;
        archive(tx, accounts::MODEL, &[other])?;
        let refund = reverse(tx, id, vals! { "mode" => "draft" })?;
        let own = tx.links(MODEL, refund, "item_ids")?[0];
        let taxes = tx.links(LINE, own, "tax_ids")?;
        let post = |tx: &mut Tx| refusal(tx.attempt(|tx| entry::post(tx, &[refund])));
        tx.set(LINE, own, "tax_ids", vec![vat])?;
        assert!(post(tx).contains("보관한 세금"));
        tx.set(LINE, own, "tax_ids", taxes)?;
        tx.set(LINE, own, "account_id", other)?;
        assert!(post(tx).contains("4020"));
        Ok(())
    })
}

#[test]
fn an_old_entry_is_reversed_with_what_it_had() -> Res<()> {
    run(|tx| {
        let (cash, owed) = (account(tx, "1010")?, account(tx, "2050")?);
        let vat = tax(tx, "sale_standard")?;
        let rows = vec![
            vals! { "account_id" => cash, "debit" => dec("5") },
            vals! { "account_id" => owed, "credit" => dec("5"), "tax_id" => vat },
        ];
        let id = entry::create_posted(tx, vals! { "date" => day("2026-11-01") }, rows)?;
        let own = tx.link(MODEL, id, "journal_id")?.unwrap();
        archive(tx, accounts::MODEL, &[cash, owed])?;
        archive(tx, TAX, &[vat])?;
        archive(tx, journals::MODEL, &[own])?;
        reverse(tx, id, vals! {})?;
        Ok(())
    })
}

#[test]
fn an_old_payment_is_taken_back() -> Res<()> {
    run(|tx| {
        let usd = currency(tx, "USD")?;
        tx.set("res.currency", usd, "active", true)?;
        rate(tx, "USD", "2026-09-01", "1300")?;
        rate(tx, "USD", "2026-11-05", "1400")?;
        let partner = partner(tx, "Papercrane")?;
        let vals = vals! {
            "partner_id" => partner, "invoice_date" => day("2026-10-01"), "currency_id" => usd,
        };
        let items = vec![item("종이", "1", "100").set("tax_ids", Vec::<i64>::new())];
        let id = invoice::create(tx, Kind::SaleInvoice, vals, items)?;
        entry::post(tx, &[id])?;
        // The rate has changed, so there is an entry for the difference as well.
        let paid = pay(tx, &[id], vals! { "date" => day("2026-11-20") })?;
        let every = tx.search(accounts::MODEL, Domain::All)?;
        archive(tx, accounts::MODEL, &every)?;
        let every = tx.search(journals::MODEL, Domain::All)?;
        archive(tx, journals::MODEL, &every)?;
        archive(tx, "res.partner", &[partner])?;
        archive(tx, "res.currency", &[usd])?;
        let entry = tx.link(payment::MODEL, paid, "move_id")?.unwrap();
        reverse(tx, entry, vals! {})?;
        assert_eq!(standing(tx, id)?.3, "not_paid");
        assert_eq!(tx.text(payment::MODEL, paid, "state")?, "reversed");
        reverse(tx, id, vals! {})?;
        assert_eq!(standing(tx, id)?.3, "reversed");
        Ok(())
    })
}

/// The refund of an invoice in dollars has another rate, and the difference stands on the account of the invoice.
#[test]
fn a_refund_at_another_rate_needs_no_new_account() -> Res<()> {
    run(|tx| {
        let usd = currency(tx, "USD")?;
        tx.set("res.currency", usd, "active", true)?;
        rate(tx, "USD", "2026-09-01", "1300")?;
        rate(tx, "USD", "2026-11-05", "1400")?;
        let partner = partner(tx, "Papercrane")?;
        let vals = vals! {
            "partner_id" => partner, "invoice_date" => day("2026-10-01"), "currency_id" => usd,
        };
        let id = invoice::create(tx, Kind::SaleInvoice, vals, vec![item("종이", "1", "100")])?;
        entry::post(tx, &[id])?;
        put_away_accounts(tx, id)?;
        let refund = reverse(tx, id, vals! {})?;
        assert_eq!(standing(tx, id)?.3, "reversed");
        assert_eq!(standing(tx, refund)?.2, "0");
        assert_eq!(tx.dec("res.partner", partner, "receivable")?, Dec::ZERO);
        let exchange = field("is_exchange").eq(true);
        assert_eq!(tx.count(matching::MODEL, exchange)?, 1);
        Ok(())
    })
}

fn put_away_accounts(tx: &mut Tx, id: i64) -> Res<()> {
    let mut own = Vec::new();
    for line in tx.links(MODEL, id, "line_ids")? {
        own.extend(tx.link(LINE, line, "account_id")?);
    }
    archive(tx, accounts::MODEL, &own)
}

/// Leaving it out by itself would post a sale without its VAT, and nobody would notice.
#[test]
fn an_archived_tax_of_the_settings_is_named_and_not_left_out() -> Res<()> {
    run(|tx| {
        let vat = tax(tx, "sale_standard")?;
        archive(tx, TAX, &[vat])?;
        let words = new_refused(tx, Kind::SaleInvoice, vec![item("책상", "1", "100")])?;
        let name = tx.text(TAX, vat, "name")?;
        assert!(words.contains(&name), "{words}");
        Ok(())
    })
}
