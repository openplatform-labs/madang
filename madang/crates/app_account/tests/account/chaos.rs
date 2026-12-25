//! Long random work, as several people do it over months. After every step the books have to be right.

use crate::agreement;
use crate::setup::*;
use app_account::entry::{self, Kind, LINE, MODEL};
use app_account::{invoice, matching, payment, settings};
use mbase::{Date, Dec, Error, Res};
use mkernel::*;
use std::collections::BTreeMap;

const KINDS: [Kind; 6] = [
    Kind::SaleInvoice,
    Kind::SaleInvoice,
    Kind::PurchaseBill,
    Kind::PurchaseBill,
    Kind::SaleRefund,
    Kind::PurchaseRefund,
];

const TAXES: [&str; 4] = ["standard", "zero", "exempt", "included"];
const TERMS: [&str; 5] = ["now", "days_30", "next_month_end", "next_month_10", "split"];

struct Dice(u64);

impl Dice {
    /// Below `end`.
    fn roll(&mut self, end: usize) -> usize {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let value = self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33;
        value.checked_rem(end as u64).unwrap() as usize
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> Option<T> {
        match from.len() {
            0 => None,
            len => Some(from[self.roll(len)]),
        }
    }

    fn day(&mut self, today: Date) -> Res<Date> {
        today.add_days((self.roll(110) as i32).saturating_neg())
    }
}

struct World {
    dice: Dice,
    partners: Vec<i64>,
    currencies: Vec<i64>,
    accounts: Vec<i64>,
    /// How posted entries looked when they were posted.
    known: BTreeMap<i64, String>,
    done: BTreeMap<&'static str, usize>,
}

const STEPS: [&str; 18] = [
    "write", "write", "write", "post", "pay", "pay", "advance", "settle", "pair", "undo", "refund",
    "part", "change", "reset", "entry", "edit", "lock", "cancel",
];

impl World {
    fn new(tx: &mut Tx, seed: u64) -> Res<World> {
        let company = partner(tx, "가온상사")?;
        let contact = vals! { "name" => "차가온", "type" => "contact", "parent_id" => company };
        let contact = tx.create("res.partner", contact)?;
        let partners = vec![
            company,
            contact,
            partner(tx, "나래물산")?,
            partner(tx, "Moon Ltd.")?,
        ];
        let mut currencies = vec![currency(tx, "KRW")?];
        for (code, rates) in [
            ("USD", ["1312.4", "1351.77", "1298.05"]),
            ("JPY", ["912.33", "934.8", "905.01"]),
        ] {
            let id = currency(tx, code)?;
            tx.set("res.currency", id, "active", true)?;
            for (date, value) in ["2026-08-01", "2026-10-15", "2026-12-01"].iter().zip(rates) {
                let vals = vals! {
                    "currency_id" => id,
                    "date" => day(date),
                    "units" => if code == "JPY" { 100 } else { 1 },
                    "value" => dec(value),
                };
                tx.create("res.currency.rate", vals)?;
            }
            currencies.push(id);
        }
        let mut accounts = Vec::new();
        for code in ["1020", "1110", "2010", "6010", "4010", "3010", "2040"] {
            accounts.push(account(tx, code)?);
        }
        Ok(World {
            dice: Dice(seed),
            partners,
            currencies,
            accounts,
            known: BTreeMap::new(),
            done: BTreeMap::new(),
        })
    }

    fn price(&mut self, currency: i64) -> Res<Dec> {
        let cents = self.dice.roll(9_000_000).saturating_add(1) as i64;
        let price = Dec::from_int(cents)?.mul_div(Dec::ONE, Dec::from(100))?;
        // Won are never written with cents, but prices for one of many pieces may be.
        if currency == self.currencies[0] && self.dice.roll(5) > 0 {
            return price.round_digits(0);
        }
        Ok(price)
    }

    fn write(&mut self, tx: &mut Tx) -> Res<()> {
        let kind = KINDS[self.dice.roll(6)];
        let side = if kind.is_sale() { "sale" } else { "purchase" };
        let currency = self.currencies[self.dice.roll(3)];
        let date = self.dice.day(tx.today())?;
        let mut items = Vec::new();
        for _ in 0..=self.dice.roll(3) {
            let mut taxes = Vec::new();
            for _ in 0..self.dice.roll(3) {
                taxes.push(tax(tx, &format!("{side}_{}", TAXES[self.dice.roll(4)]))?);
            }
            taxes.sort();
            taxes.dedup();
            let quantity = Dec::from_int(self.dice.roll(40) as i64)?.sub(Dec::from(3))?;
            items.push(vals! {
                "name" => "물건",
                "quantity" => quantity.mul_div(Dec::ONE, Dec::from(if self.dice.roll(4) == 0 { 8 } else { 1 }))?,
                "unit_price" => self.price(currency)?,
                "discount" => Dec::from_int([0, 0, 0, 5, 33][self.dice.roll(5)])?,
                "tax_ids" => taxes,
            });
        }
        let mut vals = vals! {
            "partner_id" => self.dice.pick(&self.partners),
            "invoice_date" => date,
            "currency_id" => currency,
        };
        if self.dice.roll(2) == 0 {
            let term = TERMS[self.dice.roll(5)];
            vals.put("term_id", tx.xid(&format!("account.term/{term}"))?);
        }
        if self.dice.roll(4) == 0 {
            vals.put("date", date.add_days(self.dice.roll(20) as i32)?);
        }
        let id = invoice::create(tx, kind, vals, items)?;
        if self.dice.roll(4) > 0 {
            entry::post(tx, &[id])?;
        }
        Ok(())
    }

    fn entries(&mut self, tx: &mut Tx, domain: Domain) -> Res<Option<i64>> {
        let found = tx.search(MODEL, domain)?;
        Ok(self.dice.pick(&found))
    }

    fn act(&mut self, tx: &mut Tx, step: &str) -> Res<()> {
        let is_open = field("payment_state").is_in(["not_paid", "partial"]);
        let posted = field("state").eq("posted");
        match step {
            "write" => self.write(tx),
            "post" => match self.entries(tx, field("state").eq("draft"))? {
                Some(id) => entry::post(tx, &[id]),
                None => skip(),
            },
            "pay" => {
                let mut ids = Vec::new();
                for _ in 0..=self.dice.roll(3) {
                    ids.extend(self.entries(tx, is_open.clone())?);
                }
                ids.sort();
                ids.dedup();
                let mut args = vals! { "date" => self.dice.day(tx.today())? };
                if self.dice.roll(2) == 0 {
                    let currency = self.currencies[0];
                    args.put("amount", self.price(currency)?);
                    args.put(
                        "rest",
                        if self.dice.roll(3) == 0 {
                            "close"
                        } else {
                            "open"
                        },
                    );
                }
                if ids.is_empty() {
                    return skip();
                }
                tx.run_action(MODEL, "pay", &ids, &args).map(|_| ())
            }
            "advance" => {
                let currency = self.currencies[self.dice.roll(3)];
                let vals = vals! {
                    "direction" => if self.dice.roll(3) == 0 { "out" } else { "in" },
                    "partner_id" => self.dice.pick(&self.partners),
                    "currency_id" => currency,
                    "amount" => self.price(self.currencies[1])?,
                    "date" => self.dice.day(tx.today())?,
                };
                let id = tx.create(payment::MODEL, vals)?;
                tx.run_action(payment::MODEL, "post", &[id], &vals! {})
                    .map(|_| ())
            }
            "settle" => {
                let open = field("state").eq("posted").and(field("unmatched").ne(0));
                match self.dice.pick(&tx.search(payment::MODEL, open)?) {
                    Some(id) => tx
                        .run_action(payment::MODEL, "settle", &[id], &vals! {})
                        .map(|_| ()),
                    None => skip(),
                }
            }
            "pair" => {
                let open = field("is_open").eq(true);
                let debits = tx.search(LINE, open.clone().and(field("residual").gt(0)))?;
                let Some(debit) = self.dice.pick(&debits) else {
                    return skip();
                };
                let fitting = open
                    .and(field("residual").lt(0))
                    .and(field("account_id").eq(tx.link(LINE, debit, "account_id")?))
                    .and(field("partner_id").eq(tx.link(LINE, debit, "partner_id")?));
                let Some(credit) = self.dice.pick(&tx.search(LINE, fitting)?) else {
                    return skip();
                };
                let limit = match self.dice.roll(2) {
                    0 => Some(self.price(self.currencies[1])?),
                    _ => None,
                };
                matching::pair(tx, debit, credit, limit).map(|_| ())
            }
            "undo" => match self.dice.pick(&tx.search(matching::MODEL, Domain::All)?) {
                Some(id) => matching::undo(tx, &[id]),
                None => skip(),
            },
            "refund" => {
                let Some(id) = self.entries(tx, posted)? else {
                    return skip();
                };
                let mode = if self.dice.roll(3) == 0 {
                    "draft"
                } else {
                    "now"
                };
                let args = vals! { "mode" => mode, "date" => self.dice.day(tx.today())? };
                tx.run_action(MODEL, "reverse", &[id], &args).map(|_| ())
            }
            // Some of it, and now and then a little too much.
            "part" => {
                let invoices = posted.and(field("kind").is_in(["sale_invoice", "purchase_bill"]));
                let Some(id) = self.entries(tx, invoices)? else {
                    return skip();
                };
                let mut rows = Vec::new();
                for (item, left) in invoice::refundable(tx, id)? {
                    let share = Dec::from(self.dice.roll(12) as i32);
                    let quantity = left.mul_div(share, Dec::from(10))?.round_digits(3)?;
                    rows.push(Cmd::Create(vals! { "id" => item, "quantity" => quantity }));
                }
                let args = vals! { "rows" => rows, "date" => self.dice.day(tx.today())? };
                tx.run_action(MODEL, "reverse", &[id], &args).map(|_| ())
            }
            "change" => {
                let own = field("state")
                    .eq("draft")
                    .and(field("item_of").is_set())
                    .and(field("kind").eq("item"));
                let Some(line) = self.dice.pick(&tx.search(LINE, own)?) else {
                    return skip();
                };
                let name = ["quantity", "unit_price"][self.dice.roll(2)];
                let value = tx.dec(LINE, line, name)?;
                let share = Dec::from([1, 3, 4, 5, 9][self.dice.roll(5)]);
                let value = value.mul_div(share, Dec::from(4))?.round_digits(2)?;
                tx.set(LINE, line, name, value)
            }
            "reset" => {
                let Some(id) = self.entries(tx, field("state").ne("draft"))? else {
                    return skip();
                };
                match tx.links(MODEL, id, "payment_ids")?.first() {
                    Some(payment) => {
                        tx.run_action(payment::MODEL, "reset", &[*payment], &vals! {})?
                    }
                    None => tx.run_action(MODEL, "reset", &[id], &vals! {})?,
                };
                Ok(())
            }
            "entry" => {
                let amount = self.price(self.currencies[0])?.round_digits(0)?;
                let mut lines = Vec::new();
                for name in ["debit", "credit"] {
                    let vals = vals! {
                        "account_id" => self.dice.pick(&self.accounts),
                        "partner_id" => self.partners[2],
                    };
                    lines.push(vals.set(name, amount));
                }
                let vals = vals! { "date" => self.dice.day(tx.today())? };
                entry::create_posted(tx, vals, lines).map(|_| ())
            }
            // Whoever tries, a posted entry stays as it is.
            "edit" => {
                let Some(line) = self
                    .dice
                    .pick(&tx.search(LINE, field("state").eq("posted"))?)
                else {
                    return skip();
                };
                let name = [
                    "debit",
                    "account_id",
                    "quantity",
                    "due",
                    "partner_id",
                    "amount_currency",
                ];
                match self.dice.roll(8) {
                    6 => tx.delete(LINE, &[line])?,
                    7 => {
                        let entry = tx.link(LINE, line, "move_id")?.unwrap();
                        tx.set(MODEL, entry, "date", day("2026-07-07"))?;
                    }
                    place => {
                        let value = match name[place] {
                            "account_id" => Value::Ref(self.accounts[4]),
                            "partner_id" => Value::Ref(self.partners[3]),
                            "due" => Value::from(day("2027-01-01")),
                            _ => Value::from(dec("12345")),
                        };
                        if tx.get(LINE, line, name[place])? == value {
                            return skip();
                        }
                        tx.set(LINE, line, name[place], value)?;
                    }
                }
                // The refusal comes at the end of the attempt.
                Ok(())
            }
            "lock" => {
                let company = tx.company().unwrap();
                let settings = settings::of(tx, company)?;
                let until = match self.dice.roll(2) {
                    0 => Value::Null,
                    _ => Value::from(day("2026-09-30").add_days(self.dice.roll(30) as i32)?),
                };
                tx.set(settings::MODEL, settings, "lock_date", until)
            }
            _ => match self.entries(
                tx,
                field("state")
                    .eq("draft")
                    .and(field("payment_ids").is_empty()),
            )? {
                Some(id) => tx.run_action(MODEL, "cancel", &[id], &vals! {}).map(|_| ()),
                None => skip(),
            },
        }
    }

    /// One thing that somebody does. It may be refused, but never fail in another way.
    fn step(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let step = STEPS[self.dice.roll(STEPS.len())];
        match tx.attempt(|tx| self.act(tx, step)) {
            Ok(()) => {
                let count = self.done.entry(step).or_default();
                *count = count.saturating_add(1);
            }
            Err(Error::Invalid(_)) => {}
            Err(error) => return Err(error),
        }
        Ok(step)
    }

    fn check(&mut self, tx: &mut Tx, step: &str) -> Res<()> {
        check_entries(tx, &mut self.known, step)?;
        check_numbers(tx)?;
        check_taken_back(tx)?;
        check_open_amounts(tx)
    }
}

fn skip() -> Res<()> {
    Err(Error::Invalid("nothing to do".to_string()))
}

/// Everything that must not change of a posted entry.
fn picture(tx: &mut Tx, id: i64) -> Res<String> {
    let head = [
        "name",
        "date",
        "kind",
        "journal_id",
        "commercial_id",
        "currency_id",
        "total",
    ];
    let line = [
        "id",
        "account_id",
        "partner_id",
        "debit",
        "credit",
        "amount_currency",
        "due",
        "tax_id",
    ];
    let lines = tx.links(MODEL, id, "line_ids")?;
    let lines = tx.read(LINE, &lines, &line)?;
    Ok(format!("{:?} {lines:?}", tx.read(MODEL, &[id], &head)?))
}

fn check_entries(tx: &mut Tx, known: &mut BTreeMap<i64, String>, step: &str) -> Res<()> {
    if step == "reset" {
        let mut gone = Vec::new();
        for id in known.keys() {
            if tx.text(MODEL, *id, "state")? != "posted" {
                gone.push(*id);
            }
        }
        assert!(gone.len() < 2, "one reset took back {gone:?}");
        for id in gone {
            known.remove(&id);
        }
    }
    for id in tx.search(MODEL, field("state").eq("posted"))? {
        let lines = tx.links(MODEL, id, "line_ids")?;
        let debit = tx.sum(LINE, &lines, "debit")?;
        assert_eq!(debit, tx.sum(LINE, &lines, "credit")?, "after {step}");
        let now = picture(tx, id)?;
        let before = known.entry(id).or_insert_with(|| now.clone());
        assert_eq!(*before, now, "changed by {step}");
    }
    for id in known.keys() {
        assert_eq!(tx.text(MODEL, *id, "state")?, "posted", "after {step}");
    }
    Ok(())
}

/// Refunds never come to more than their invoice, and what has taken back a payment stands against it to the last won.
fn check_taken_back(tx: &mut Tx) -> Res<()> {
    let mut refunded: BTreeMap<i64, Dec> = BTreeMap::new();
    let back = field("reversed_id")
        .is_set()
        .and(field("state").eq("posted"));
    for id in tx.search(MODEL, back)? {
        let original = tx.link(MODEL, id, "reversed_id")?.unwrap();
        if Kind::of(tx, id)?.is_document() {
            let sum = refunded.entry(original).or_default();
            *sum = sum.add(tx.dec(MODEL, id, "total")?)?;
        }
    }
    for (invoice, sum) in refunded {
        assert_eq!(tx.text(MODEL, invoice, "state")?, "posted");
        assert!(sum <= tx.dec(MODEL, invoice, "total")?, "{sum:?} refunded");
        for item in tx.links(MODEL, invoice, "item_ids")? {
            let all = tx.dec(LINE, item, "quantity")?;
            let mut back = Dec::ZERO;
            for own in tx.links(LINE, item, "refund_item_ids")? {
                if tx.text(LINE, own, "state")? == "posted" {
                    back = back.add(tx.dec(LINE, own, "quantity")?)?;
                }
            }
            assert!(back.abs()? <= all.abs()?, "{back:?} of {all:?} came back");
        }
    }
    for id in tx.search(payment::MODEL, field("state").eq("reversed"))? {
        let entry = tx.link(payment::MODEL, id, "move_id")?;
        let back = tx.find(MODEL, field("reversed_id").eq(entry))?.unwrap();
        assert_eq!(tx.text(MODEL, back, "state")?, "posted");
        assert_eq!(tx.dec(payment::MODEL, id, "unmatched")?, Dec::ZERO);
    }
    Ok(())
}

/// Every series goes from 1 on without a gap, and a number is there once.
fn check_numbers(tx: &mut Tx) -> Res<()> {
    let mut found: BTreeMap<String, Vec<i64>> = BTreeMap::new();
    for id in tx.search(MODEL, field("name").is_set())? {
        let series = tx.text(MODEL, id, "series")?;
        let number = tx.int(MODEL, id, "number")?;
        assert_eq!(tx.text(MODEL, id, "name")?, format!("{series}{number:05}"));
        found.entry(series).or_default().push(number);
    }
    for (series, mut numbers) in found {
        numbers.sort();
        let wanted: Vec<i64> = (1..=numbers.len() as i64).collect();
        assert_eq!(numbers, wanted, "{series}");
    }
    let posted = field("state").eq("posted").and(field("name").is_empty());
    assert_eq!(tx.count(MODEL, posted)?, 0);
    Ok(())
}

/// What is open is what was asked for less what was matched, on every side that shows it.
fn check_open_amounts(tx: &mut Tx) -> Res<()> {
    let mut of_line: BTreeMap<i64, [Dec; 2]> = BTreeMap::new();
    for id in tx.search(matching::MODEL, Domain::All)? {
        for (side, is_debit) in [("debit_line_id", true), ("credit_line_id", false)] {
            let line = tx.link(matching::MODEL, id, side)?.unwrap();
            let sums = of_line.entry(line).or_default();
            for (sum, name) in sums.iter_mut().zip(["amount", "amount_currency"]) {
                let amount = tx.dec(matching::MODEL, id, name)?;
                assert!(!amount.is_negative());
                *sum = if is_debit {
                    sum.add(amount)?
                } else {
                    sum.sub(amount)?
                };
            }
        }
    }
    let mut open_of_partner: BTreeMap<(Option<i64>, Option<i64>), Dec> = BTreeMap::new();
    for line in tx.search(LINE, field("account_type").is_in(["receivable", "payable"]))? {
        if tx.text(LINE, line, "state")? != "posted" {
            assert!(!of_line.contains_key(&line), "a match of a draft");
            continue;
        }
        let matched = of_line.get(&line).copied().unwrap_or_default();
        for (place, (name, open)) in [
            ("balance", "residual"),
            ("amount_currency", "residual_currency"),
        ]
        .iter()
        .enumerate()
        {
            let all = tx.dec(LINE, line, name)?;
            let rest = tx.dec(LINE, line, open)?;
            assert_eq!(rest, all.sub(matched[place])?);
            // It moves from the amount to zero and never past it.
            assert!(rest.is_zero() || rest.is_negative() == all.is_negative());
        }
        // Nothing of the books is left when nothing is owed any more.
        let is_exchange = tx.flag(LINE, line, "move_id.is_exchange")?;
        if tx.dec(LINE, line, "residual_currency")?.is_zero() && !is_exchange {
            let own = tx.dec(LINE, line, "residual")?;
            let all = tx.dec(LINE, line, "amount_currency")?;
            assert!(own.is_zero() || all.is_zero(), "{own:?} left");
        }
        let key = (
            tx.link(LINE, line, "partner_id")?,
            tx.link(LINE, line, "account_id")?,
        );
        let sum = open_of_partner.entry(key).or_default();
        *sum = sum.add(tx.dec(LINE, line, "residual")?)?;
    }
    for ((partner, account), open) in open_of_partner {
        let own = field("partner_id")
            .eq(partner)
            .and(field("account_id").eq(account));
        let lines = tx.search(LINE, own.and(field("state").eq("posted")))?;
        assert_eq!(tx.sum(LINE, &lines, "balance")?, open);
    }
    let documents = field("state").eq("posted").and(field("kind").ne("entry"));
    for id in tx.search(MODEL, documents)? {
        let total = tx.dec(MODEL, id, "total")?;
        let residual = tx.dec(MODEL, id, "residual")?;
        assert!(!residual.is_negative() && residual <= total);
        let mut matched = Dec::ZERO;
        let mut items = Dec::ZERO;
        for line in tx.links(MODEL, id, "line_ids")? {
            if tx.text(LINE, line, "kind")? == "due" {
                let sums = of_line.get(&line).copied().unwrap_or_default();
                matched = matched.add(sums[1].abs()?)?;
            } else {
                items = items.add(tx.dec(LINE, line, "amount_currency")?)?;
            }
        }
        assert_eq!(residual, total.sub(matched)?);
        assert_eq!(items.abs()?, total);
        let state = tx.text(MODEL, id, "payment_state")?;
        let is_paid = matches!(state.as_str(), "paid" | "reversed");
        assert_eq!(is_paid, residual.is_zero(), "{state} with {residual:?}");
        assert_eq!(tx.date(MODEL, id, "next_due")?.is_none(), is_paid);
    }
    Ok(())
}

fn work(seed: u64, steps: usize) -> Res<()> {
    let mut office = Office::new()?;
    let views = &office.views;
    let db = &mut office.db;
    let mut world = db.run(&Ctx::system(), |tx| World::new(tx, seed))?;
    for count in 0..steps {
        db.run(&Ctx::system(), |tx| {
            let step = world.step(tx)?;
            world.check(tx, step)
        })?;
        if count % 25 == 24 {
            let on = world.dice.day(day("2026-12-24"))?;
            db.run(&Ctx::system(), |tx| agreement::check(tx, views, on))?;
            db.audit()?;
        }
    }
    let mut figures = 0;
    for first_month in [1, 4, 11] {
        for _ in 0..4 {
            let (one, other) = (
                world.dice.day(day("2026-12-24"))?,
                world.dice.day(day("2026-12-24"))?,
            );
            let found = db.run(&Ctx::system(), |tx| {
                let company = tx.company().unwrap();
                let settings = settings::of(tx, company)?;
                tx.set(settings::MODEL, settings, "fiscal_month", first_month)?;
                agreement::check_figures(tx, views, one.min(other), one.max(other))
            })?;
            figures = found.saturating_add(figures);
        }
    }
    assert!(figures > 100, "only {figures} figures");
    for step in STEPS {
        let count = world.done.get(step).copied().unwrap_or(0);
        assert_eq!(count == 0, step == "edit", "{step}: {count}");
    }
    Ok(())
}

#[test]
fn the_books_stay_right_1() -> Res<()> {
    work(11, 400)
}

#[test]
fn the_books_stay_right_2() -> Res<()> {
    work(222, 400)
}

#[test]
fn the_books_stay_right_3() -> Res<()> {
    work(3333, 400)
}

#[test]
fn the_books_stay_right_4() -> Res<()> {
    work(44444, 400)
}
