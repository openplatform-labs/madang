//! Long random months of buying, selling and paying. `app_valuation` runs the same storms with its entries on top.

use crate::chance::Chance;
use crate::shared::*;
use app_account::{entry, invoice};
use app_purchase::bill::{self, What};
use app_purchase::order::steps;
use app_purchase::reorder;
use app_stock::complete::{self, Entry, Rest};
use app_stock::plan::{self, Plan, Want};
use app_stock::transfer::Kind;
use app_stock::{count, returns, shift, value};
use mbase::{Dec, Error, Res};
use mkernel::*;
use std::collections::BTreeSet;

pub struct Storm {
    chance: Chance,
    vendors: Vec<i64>,
    products: Vec<i64>,
    taxes: Vec<i64>,
    /// For the stock and for clearing, two of each.
    accounts: [Vec<i64>; 2],
    next_lot: usize,
}

const TRANSFER: &str = "stock.transfer";
const STOCK_MOVE: &str = "stock.move";
const PRODUCT: &str = "product.product";

impl Storm {
    fn begin(tx: &mut Tx, seed: u64) -> Res<Storm> {
        let home = vendor(tx, "가온지업")?;
        let abroad = vendor(tx, "Moon Paper")?;
        let dollar = rate(tx, "USD", "2026-09-01", "1391.5")?;
        rate(tx, "USD", "2026-12-20", "1368.25")?;
        tx.set("res.partner", abroad, "purchase_currency_id", dollar)?;
        let mut products = vec![product(tx, "도화지", "90")?, product(tx, "연필", "31.7")?];
        let vals = vals! {
            "name" => "완충재",
            "unit_id" => tx.xid("base.unit/kg")?,
            "cost" => dec("3.3"),
        };
        products.push(tx.create(PRODUCT, vals)?);
        let vals = vals! { "name" => "잉크", "tracking" => "lot", "cost" => 700 };
        products.push(tx.create(PRODUCT, vals)?);
        let vals = vals! { "name" => "끈", "is_stocked" => false, "cost" => 12 };
        products.push(tx.create(PRODUCT, vals)?);
        let vals = vals! { "name" => "인쇄", "type" => "service", "cost" => 5000 };
        products.push(tx.create(PRODUCT, vals)?);
        let vals = vals! {
            "name" => "외주", "type" => "service", "purchase_basis" => "amount", "cost" => 765432,
        };
        products.push(tx.create(PRODUCT, vals)?);
        let vals = vals! { "name" => "상자", "purchase_basis" => "ordered", "cost" => 210 };
        products.push(tx.create(PRODUCT, vals)?);
        for product in products.iter().take(3) {
            offer(tx, home, *product, "1", "88.5")?;
        }
        let own = tx.find("stock.warehouse", Domain::All)?;
        for product in products.iter().take(2) {
            let vals = vals! {
                "product_id" => *product,
                "warehouse_id" => own,
                "min" => 10,
                "max" => 30,
            };
            tx.create("stock.reorder", vals)?;
        }
        let mut taxes = Vec::new();
        for name in ["standard", "included", "zero"] {
            taxes.push(tx.xid(&format!("account.tax/purchase_{name}"))?);
        }
        let mut accounts = [Vec::new(), Vec::new()];
        for (own, (old, new, kind)) in accounts.iter_mut().zip([
            ("1210", "1219", "inventory"),
            ("2090", "2099", "current_liability"),
        ]) {
            own.extend(tx.find("account.account", field("code").eq(old))?);
            let vals = vals! { "code" => new, "name" => "다른 계정", "type" => kind };
            own.push(tx.create("account.account", vals)?);
        }
        let vals = vals! { "name" => "딴 분류", "parent_id" => tx.xid("base.category/goods")? };
        tx.create("product.category", vals)?;
        Ok(Storm {
            chance: Chance::new(seed),
            vendors: vec![home, abroad],
            products,
            taxes,
            accounts,
            next_lot: 0,
        })
    }

    fn any(&mut self, tx: &mut Tx, model: &str, domain: Domain) -> Res<Option<i64>> {
        let found = tx.search(model, domain)?;
        Ok(self.chance.pick(&found))
    }

    fn number(&mut self, end: usize) -> Dec {
        Dec::from_int(self.chance.below(end) as i64).unwrap()
    }

    /// From one piece on, or with grams for what is weighed.
    fn quantity(&mut self, tx: &mut Tx, product: i64) -> Res<Dec> {
        let whole = self.number(14).add(Dec::ONE)?;
        if tx.dec(PRODUCT, product, "unit_id.step")? == Dec::ONE {
            return Ok(whole);
        }
        whole.add(self.number(1000).mul(dec("0.001"))?)
    }

    fn price(&mut self) -> Res<Dec> {
        match self.chance.below(3) {
            0 => self.number(400).mul(dec("0.37")),
            _ => self.number(2000).add(Dec::ONE),
        }
    }

    fn step(&mut self, tx: &mut Tx) -> Res<&'static str> {
        match self.chance.below(28) {
            0..=3 => self.order(tx),
            4 => self.confirm(tx),
            5..=8 => self.receive(tx),
            9 | 10 => self.send_back(tx),
            11..=13 => self.bill(tx),
            14 => self.post(tx),
            15 => self.reset(tx),
            16 => self.refund(tx),
            17 | 18 => self.change(tx),
            19 => self.stop(tx),
            20 => self.cancel(tx),
            21 | 22 => self.sell(tx),
            23 => self.count(tx),
            24 => self.scrap(tx),
            25 => self.reorder(tx),
            26 => self.account(tx),
            _ => self.take(tx),
        }
    }

    fn order(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let partner = self.chance.pick(&self.vendors);
        let mut lines = Vec::new();
        for _ in 0..=self.chance.below(3) {
            let product = self.chance.pick(&self.products).unwrap();
            let mut vals = vals! {
                "product_id" => product,
                "quantity" => self.quantity(tx, product)?,
            };
            let own = tx.link(PRODUCT, product, "unit_id")?;
            if own == Some(tx.xid("base.unit/piece")?) && self.chance.once_in(3) {
                vals.put("unit_id", tx.xid("base.unit/dozen")?);
            }
            if !self.chance.once_in(3) {
                vals.put("unit_price", self.price()?);
            }
            if self.chance.once_in(3) {
                vals.put("discount", self.number(40));
            }
            if self.chance.once_in(3) {
                vals.put("tax_ids", vec![self.chance.pick(&self.taxes).unwrap()]);
            }
            lines.push(Cmd::Create(vals));
        }
        let vals = vals! { "partner_id" => partner, "line_ids" => lines };
        let order = tx.create(ORDER, vals)?;
        if !self.chance.once_in(4) {
            confirm(tx, order)?;
        }
        Ok("order")
    }

    fn confirm(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let open = field("state").is_in(["draft", "sent"]);
        let Some(order) = self.any(tx, ORDER, open)? else {
            return Ok("nothing");
        };
        confirm(tx, order)?;
        Ok("confirm")
    }

    /// New lots for what comes in. What goes out of the stock takes what is reserved.
    fn lots(&mut self, tx: &mut Tx, id: i64, quantity: Dec) -> Res<Vec<(String, Dec)>> {
        let is_arriving = !tx.flag(STOCK_MOVE, id, "source_id.is_counted")?;
        let is_tracked = tx.text(STOCK_MOVE, id, "product_id.tracking")? == "lot";
        if !is_tracked || !is_arriving || quantity.is_zero() {
            return Ok(Vec::new());
        }
        self.next_lot = self.next_lot.saturating_add(1);
        Ok(vec![(format!("N{}", self.next_lot), quantity)])
    }

    /// All of it, less, or more than expected.
    fn receive(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let open = field("state").not_in(["done", "cancelled"]);
        let Some(transfer) = self.any(tx, TRANSFER, open)? else {
            return Ok("nothing");
        };
        let is_partial = self.chance.once_in(2);
        let mut entries = Vec::new();
        for planned in complete::planned(tx, transfer)? {
            let product = tx.link(STOCK_MOVE, planned.move_id, "product_id")?.unwrap();
            let quantity = if is_partial && self.chance.once_in(2) {
                self.quantity(tx, product)?
            } else {
                planned.quantity
            };
            let lots = if planned.lots.is_empty() {
                self.lots(tx, planned.move_id, quantity)?
            } else {
                planned.lots
            };
            entries.push(Entry {
                move_id: planned.move_id,
                quantity,
                lots,
            });
        }
        let rest = if self.chance.once_in(5) {
            Rest::Drop
        } else {
            Rest::Later
        };
        let today = tx.today();
        complete::complete_with(tx, transfer, &entries, rest, today)?;
        Ok("receive")
    }

    /// Also what went back may come again.
    fn send_back(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let done = field("state")
            .eq("done")
            .and(field("kind").is_in(["in", "out"]));
        let Some(transfer) = self.any(tx, TRANSFER, done)? else {
            return Ok("nothing");
        };
        let mut parts = Vec::new();
        for id in tx.links(TRANSFER, transfer, "move_ids")? {
            if tx.text(STOCK_MOVE, id, "state")? == "done" {
                let product = tx.link(STOCK_MOVE, id, "product_id")?.unwrap();
                let most = returns::returnable(tx, id)?;
                parts.push((id, self.quantity(tx, product)?.min(most)));
            }
        }
        let back = returns::create(tx, transfer, &parts)?;
        if self.chance.once_in(2) {
            let today = tx.today();
            complete::complete(tx, back, today)?;
        }
        Ok("send back")
    }

    fn bill(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let mut orders = BTreeSet::new();
        let confirmed = field("state").eq("confirmed");
        for _ in 0..=self.chance.below(3) {
            orders.extend(self.any(tx, ORDER, confirmed.clone())?);
        }
        let orders: Vec<i64> = orders.into_iter().collect();
        if orders.is_empty() {
            return Ok("nothing");
        }
        let what = if self.chance.once_in(4) {
            What::Ordered
        } else {
            What::Owed
        };
        let days = self.chance.below(30) as i32;
        let date = tx.today().add_days(days.saturating_neg())?;
        for bill in bill::create(tx, &orders, what, Some(date), "B-1")? {
            for item in tx.links(MOVE, bill, "item_ids")? {
                if tx.text(ITEM, item, "kind")? != "item" {
                    continue;
                }
                if self.chance.once_in(4) {
                    let price = self.price()?;
                    tx.set(ITEM, item, "unit_price", price)?;
                }
                if self.chance.once_in(6) {
                    let quantity = self.number(20);
                    tx.set(ITEM, item, "quantity", quantity)?;
                }
            }
            if !self.chance.once_in(4) {
                entry::post(tx, &[bill])?;
            }
        }
        Ok("bill")
    }

    fn bill_in(&mut self, tx: &mut Tx, state: &str) -> Res<Option<i64>> {
        let own = field("state")
            .eq(state)
            .and(field("kind").is_in(["purchase_bill", "purchase_refund"]));
        self.any(tx, MOVE, own)
    }

    fn post(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let Some(bill) = self.bill_in(tx, "draft")? else {
            return Ok("nothing");
        };
        if self.chance.once_in(4) {
            tx.run_action(MOVE, "cancel", &[bill], &Vals::new())?;
            return Ok("cancel bill");
        }
        entry::post(tx, &[bill])?;
        Ok("post")
    }

    fn reset(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let Some(bill) = self.bill_in(tx, "posted")? else {
            return Ok("nothing");
        };
        tx.run_action(MOVE, "reset", &[bill], &Vals::new())?;
        Ok("reset")
    }

    fn refund(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let Some(bill) = self.bill_in(tx, "posted")? else {
            return Ok("nothing");
        };
        let args = vals! { "date" => tx.today(), "reason" => "잘못 적음" };
        tx.run_action(MOVE, "reverse", &[bill], &args)?;
        Ok("refund")
    }

    /// The order says something else after it was given.
    fn change(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let given = field("state").eq("confirmed").and(field("kind").eq("item"));
        let Some(line) = self.any(tx, LINE, given)? else {
            return Ok("nothing");
        };
        match self.chance.below(5) {
            4 => {
                let basis = ["amount", "ordered"][self.chance.below(2)];
                tx.set(LINE, line, "basis", basis)?;
            }
            0 => {
                let price = self.price()?;
                tx.set(LINE, line, "unit_price", price)?;
            }
            1 => {
                let order = tx.link(LINE, line, "order_id")?.unwrap();
                let due = tx.today().add_days(self.chance.below(20) as i32)?;
                tx.set(ORDER, order, "due", due)?;
            }
            _ => {
                let product = tx.link(LINE, line, "product_id")?.unwrap();
                let quantity = self.quantity(tx, product)?;
                tx.set(LINE, line, "quantity", quantity)?;
            }
        }
        Ok("change")
    }

    fn stop(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let partial = field("receipt_state").eq("partial");
        let Some(order) = self.any(tx, ORDER, partial)? else {
            return Ok("nothing");
        };
        steps::stop(tx, order)?;
        Ok("stop")
    }

    fn cancel(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let Some(order) = self.any(tx, ORDER, Domain::All)? else {
            return Ok("nothing");
        };
        if tx.text(ORDER, order, "state")? == "cancelled" {
            steps::reopen(tx, order)?;
            return Ok("reopen");
        }
        steps::cancel(tx, order)?;
        Ok("cancel")
    }

    fn sell(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let product = self.chance.pick(&self.products).unwrap();
        let want = Want {
            product,
            quantity: self.quantity(tx, product)?,
            unit: tx.link(PRODUCT, product, "unit_id")?.unwrap(),
            set: Vals::new(),
        };
        let plan = Plan {
            kind: Kind::Out,
            warehouse: tx.find("stock.warehouse", Domain::All)?.unwrap(),
            partner: None,
            date: tx.today(),
            origin: String::new(),
            set: Vals::new(),
            wants: vec![want],
        };
        if let Some(transfer) = plan::create(tx, &plan)?
            && tx.text(TRANSFER, transfer, "state")? == "ready"
        {
            let today = tx.today();
            complete::complete(tx, transfer, today)?;
        }
        Ok("sell")
    }

    fn count(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let Some(quant) = self.any(tx, "stock.quant", Domain::All)? else {
            return Ok("nothing");
        };
        let place = tx.link("stock.quant", quant, "location_id")?.unwrap();
        let counts = count::plan(tx, place)?;
        if let Some(id) = self.chance.pick(&counts) {
            let product = tx.link("stock.count", id, "product_id")?.unwrap();
            let found = self.quantity(tx, product)?;
            count::enter(tx, id, found)?;
            let today = tx.today();
            count::post(tx, id, today)?;
        }
        Ok("count")
    }

    fn scrap(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let Some(quant) = self.any(tx, "stock.quant", field("quantity").gt(0))? else {
            return Ok("nothing");
        };
        let today = tx.today();
        if self.chance.once_in(3) {
            let product = tx.link("stock.quant", quant, "product_id")?.unwrap();
            let cost = self.price()?;
            let company = tx.xid("base.company")?;
            tx.in_company(Some(company), |tx| {
                value::revalue(tx, product, cost, today, "시세")
            })?;
            return Ok("revalue");
        }
        let scrap = app_stock::location::scrap(tx)?;
        shift::shift(tx, quant, scrap, Dec::ONE, today, "젖음")?;
        Ok("scrap")
    }

    fn reorder(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let needs = app_stock::reorder::needs(tx, None)?;
        if needs.is_empty() {
            return Ok("nothing");
        }
        reorder::ask(tx, &needs)?;
        assert_eq!(app_stock::reorder::needs(tx, None)?, Vec::new());
        Ok("reorder")
    }

    /// The accountant wants other accounts, or puts a product somewhere else.
    fn account(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let categories = tx.search("product.category", Domain::All)?;
        let category = self.chance.pick(&categories).unwrap();
        if self.chance.once_in(2) {
            let product = self.chance.pick(&self.products).unwrap();
            if tx.text(PRODUCT, product, "type")? == "goods" {
                tx.set(PRODUCT, product, "category_id", category)?;
            }
            return Ok("category");
        }
        let place = self.chance.below(2);
        let account = self.chance.pick(&self.accounts[place]);
        tx.set(
            "product.category",
            category,
            ["stock_id", "transit_id"][place],
            account,
        )?;
        Ok("account")
    }

    /// Somebody wrote a bill down and looks for its orders later.
    fn take(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let partner = self.chance.pick(&self.vendors);
        let order = field("partner_id")
            .eq(partner)
            .and(field("invoice_state").eq("to_bill"));
        let Some(order) = self.any(tx, ORDER, order)? else {
            return Ok("nothing");
        };
        let vals = vals! {
            "partner_id" => partner,
            "invoice_date" => tx.today(),
            "currency_id" => tx.link(ORDER, order, "currency_id")?,
        };
        let bill = invoice::create(tx, entry::Kind::PurchaseBill, vals, Vec::new())?;
        let mut rows = Vec::new();
        for line in lines(tx, order)? {
            let open = tx.dec(LINE, line, "open_amount")?;
            if open.is_positive() {
                let step = tx.dec(LINE, line, "currency_id.rounding")?;
                let part = open.mul_div(self.number(100).add(Dec::ONE)?, Dec::from(100))?;
                let part = part.round_step(step, mbase::Round::Down)?;
                rows.push(Cmd::Create(vals! { "id" => line, "amount" => part }));
            }
            let quantity = tx.dec(LINE, line, "to_bill")?.round_digits(4)?;
            if quantity.is_positive() {
                rows.push(Cmd::Create(vals! { "id" => line, "quantity" => quantity }));
            }
        }
        if rows.is_empty() {
            return Ok("nothing");
        }
        tx.run_action(MOVE, "take_orders", &[bill], &vals! { "lines" => rows })?;
        entry::post(tx, &[bill])?;
        Ok("take")
    }
}

/// One step, or some of them as a part of something greater. There all hooks wait for the end, like in an action.
fn blow(tx: &mut Tx, storm: &mut Storm) -> Res<&'static str> {
    if storm.chance.once_in(2) {
        return storm.step(tx);
    }
    tx.together(|tx| {
        for _ in 0..storm.chance.below(3) {
            storm.step(tx)?;
        }
        storm.step(tx)
    })
}

/// Gives what it did.
fn run(
    seed: u64,
    steps: usize,
    open: fn() -> Res<Db>,
    check: fn(&mut Tx) -> Res<()>,
) -> Res<BTreeSet<&'static str>> {
    let mut db = open()?;
    let mut storm = db.run(&Ctx::system(), |tx| Storm::begin(tx, seed))?;
    let mut done = BTreeSet::new();
    for number in 0..steps {
        let place = format!("seed {seed}, step {number}");
        let name = match db.run(&Ctx::system(), |tx| blow(tx, &mut storm)) {
            Ok(name) => name,
            // This one is for changes of a state that the rules don't know, which is never the user's mistake.
            Err(Error::Invalid(text)) if !text.contains("현재 상태") => {
                if std::env::var("STORM_TALKS").is_ok() {
                    eprintln!("{place}: {text}");
                }
                "refused"
            }
            Err(error) => return Err(Error::Bug(format!("{place}: {error:?}"))),
        };
        db.run(&Ctx::system(), check)
            .map_err(|error| Error::Bug(format!("{place}, {name}: {error:?}")))?;
        done.insert(name);
    }
    db.audit()
        .map_err(|error| Error::Bug(format!("seed {seed}: {error:?}")))?;
    Ok(done)
}

/// Several of them, which together have to have done everything and not only been refused.
pub fn storms(
    seeds: std::ops::Range<u64>,
    steps: usize,
    open: fn() -> Res<Db>,
    check: fn(&mut Tx) -> Res<()>,
) -> Res<()> {
    let mut all = BTreeSet::new();
    for seed in seeds {
        all.extend(run(seed, steps, open, check)?);
    }
    for name in [
        "order",
        "confirm",
        "receive",
        "send back",
        "bill",
        "post",
        "cancel bill",
        "reset",
        "refund",
        "change",
        "stop",
        "cancel",
        "reopen",
        "sell",
        "count",
        "scrap",
        "revalue",
        "reorder",
        "take",
        "category",
        "account",
    ] {
        assert!(all.contains(name), "{name} never worked: {all:?}");
    }
    Ok(())
}
