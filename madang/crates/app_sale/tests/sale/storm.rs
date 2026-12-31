//! One long random season of selling: orders come and change, goods go out in parts and come back, invoices are made,
//! posted, refunded and cancelled in any order.

use crate::chance::Chance;
use crate::setup::{Shop, dec, goods, partner, receive, service};
use app_account::entry;
use app_sale::{billing, check, line, order};
use app_stock::complete::{self, Entry, Rest};
use app_stock::{returns, steps, transfer};
use mbase::{Dec, Error, Res};
use mkernel::*;

const UNFINISHED: [&str; 4] = ["draft", "waiting", "partial", "ready"];

pub struct Storm {
    pub chance: Chance,
    pub ann: i64,
    pub customers: Vec<i64>,
    pub products: Vec<i64>,
    pub taxes: Vec<i64>,
}

/// What a step did, and the orders whose invoices it made.
pub struct Done {
    pub name: &'static str,
    pub billed: Vec<i64>,
}

fn done(name: &'static str) -> Res<Done> {
    Ok(Done {
        name,
        billed: Vec::new(),
    })
}

impl Storm {
    pub fn begin(shop: &mut Shop, seed: u64) -> Res<Storm> {
        let ann = shop.people.ann;
        shop.system(|tx| {
            let mut products = Vec::new();
            for (name, price) in [("펜", "333"), ("종이", "1234.5"), ("상자", "99.99")] {
                products.push(goods(tx, name, price, 300)?);
            }
            let kilogram = tx.xid("base.unit/kg")?;
            let vals = vals! { "name" => "완충재", "unit_id" => kilogram, "list_price" => dec("71.7") };
            products.push(tx.create("product.product", vals)?);
            products.push(service(tx, "설치", "50001")?);
            let help = service(tx, "상담", "33333")?;
            tx.set("product.product", help, "invoice_rule", "delivered")?;
            products.push(help);
            let parts = service(tx, "공사", "7654321")?;
            tx.set("product.product", parts, "invoice_rule", "amount")?;
            products.push(parts);
            let ahead = goods(tx, "주문 제작", "7777", 0)?;
            tx.set("product.product", ahead, "invoice_rule", "ordered")?;
            products.push(ahead);

            let dollar = tx.page("res.currency", &Query::new(field("name").eq("USD")).archived())?[0];
            tx.set("res.currency", dollar, "active", true)?;
            let rate = vals! { "currency_id" => dollar, "date" => crate::setup::day("2026-01-01"), "value" => dec("1380") };
            tx.create("res.currency.rate", rate)?;
            let list = tx.create(
                "product.pricelist",
                vals! { "name" => "수출", "currency_id" => dollar },
            )?;
            let mut customers = vec![partner(tx, "모의상사")?, partner(tx, "가상문구")?];
            let abroad = vals! { "name" => "Sample Trading", "pricelist_id" => list };
            customers.push(tx.create("res.partner", abroad)?);
            let mut taxes = Vec::new();
            for tax in tx.search("account.tax", field("use").eq("sale"))? {
                if tx.text("account.tax", tax, "kind")? == "percent" {
                    taxes.push(tax);
                }
            }
            let account = tx.link("account.tax", taxes[0], "account_id")?;
            for (name, amount, included) in [("봉사료", "3.3", false), ("안에 든 세금", "7", true)] {
                let vals = vals! {
                    "name" => name, "use" => "sale", "kind" => "percent", "amount" => dec(amount),
                    "price_included" => included, "account_id" => account,
                };
                taxes.push(tx.create("account.tax", vals)?);
            }
            Ok(Storm {
                chance: Chance::new(seed),
                ann,
                customers: customers.clone(),
                products,
                taxes,
            })
        })
    }

    fn quantity(&mut self, tx: &mut Tx, product: i64) -> Res<Dec> {
        let whole = Dec::from_int(i64::try_from(self.chance.below(9)).unwrap_or(0))?;
        let step = tx.sudo(|tx| tx.dec("product.product", product, "unit_id.step"))?;
        if step == Dec::ONE {
            return whole.add(Dec::ONE);
        }
        let part = Dec::from_int(i64::try_from(self.chance.below(1000)).unwrap_or(0))?;
        whole.add(part.mul(step)?)
    }

    fn any(&mut self, tx: &mut Tx, model: &str, domain: Domain) -> Res<Option<i64>> {
        let found = tx.sudo(|tx| tx.search(model, domain))?;
        Ok(self.chance.pick(&found))
    }

    fn order_in(&mut self, tx: &mut Tx, states: &[&str]) -> Res<Option<i64>> {
        let states: Vec<String> = states.iter().map(|state| state.to_string()).collect();
        self.any(tx, order::MODEL, field("state").is_in(states))
    }

    /// Runs as the seller. What the warehouse and the books do runs without rights.
    pub fn step(&mut self, tx: &mut Tx) -> Res<Done> {
        match self.chance.below(30) {
            0 | 1 => self.quote(tx),
            2 | 3 => self.act(tx, "confirm", &["draft", "sent"]),
            4 => self.add_line(tx),
            5 | 6 => self.change_quantity(tx),
            7 => self.change_product(tx),
            8 => self.change_price(tx),
            9..=11 => tx.sudo(|tx| self.ship(tx)),
            12 => tx.sudo(|tx| self.send_back(tx)),
            13 => tx.sudo(|tx| self.cancel_transfer(tx)),
            14 => tx.sudo(|tx| self.receive(tx)),
            15..=17 => self.invoice(tx),
            18 | 19 => self.invoice_some(tx),
            20 | 21 => tx.sudo(|tx| self.on_entry(tx, "post", "draft")),
            22 => tx.sudo(|tx| self.on_entry(tx, "cancel", "draft")),
            23 => tx.sudo(|tx| self.refund(tx)),
            24 => tx.sudo(|tx| self.on_entry(tx, "reset", "posted")),
            25 => self.deposit(tx),
            26 => self.act(tx, "cancel", &["draft", "sent", "confirmed"]),
            27 => match self.chance.below(4) {
                0 => self.act(tx, "reset", &["cancelled"]),
                1 => self.act(tx, "reprice", &["draft", "sent"]),
                2 => self.act_where(tx, "replan", field("has_missing").eq(true)),
                _ => self.act(tx, "lock", &["confirmed"]),
            },
            28 => match self.chance.below(3) {
                0 => self.act(tx, "finish", &["confirmed"]),
                1 => self.act_where(tx, "reopen", field("is_closed").eq(true)),
                _ => tx.sudo(|tx| self.act_where(tx, "unlock", field("is_locked").eq(true))),
            },
            _ => self.serve(tx),
        }
    }

    fn line(&mut self, tx: &mut Tx) -> Res<Vals> {
        let product = self.chance.pick(&self.products).unwrap_or(0);
        let mut vals = vals! { "product_id" => product, "quantity" => self.quantity(tx, product)? };
        let piece = tx.xid("base.unit/piece")?;
        let unit = tx.sudo(|tx| tx.link("product.product", product, "unit_id"))?;
        if unit == Some(piece) && self.chance.once_in(4) {
            vals.put("unit_id", tx.xid("base.unit/dozen")?);
        }
        if self.chance.once_in(4) {
            vals.put("discount", self.percent(100)?);
        }
        if self.chance.once_in(3) {
            let mut taxes = Vec::new();
            for tax in self.taxes.clone() {
                if self.chance.once_in(3) {
                    taxes.push(tax);
                }
            }
            vals.put("tax_ids", taxes);
        }
        Ok(vals)
    }

    /// With two digits, and less than `end`.
    fn percent(&mut self, end: usize) -> Res<Dec> {
        let raw =
            Dec::from_int(i64::try_from(self.chance.below(end.saturating_mul(100))).unwrap_or(0))?;
        raw.div(Dec::from(100))
    }

    fn quote(&mut self, tx: &mut Tx) -> Res<Done> {
        let mut lines = Vec::new();
        for _ in 0..self.chance.below(4).saturating_add(1) {
            if self.chance.once_in(5) {
                let kind = if self.chance.once_in(2) {
                    "section"
                } else {
                    "note"
                };
                lines.push(Cmd::Create(
                    vals! { "kind" => kind, "name" => "따로 적은 말" },
                ));
            }
            lines.push(Cmd::Create(self.line(tx)?));
        }
        let vals = vals! {
            "partner_id" => self.chance.pick(&self.customers),
            "line_ids" => lines,
        };
        tx.create(order::MODEL, vals)?;
        done("quote")
    }

    fn act(&mut self, tx: &mut Tx, action: &'static str, states: &[&str]) -> Res<Done> {
        let states: Vec<String> = states.iter().map(|state| state.to_string()).collect();
        self.act_where(tx, action, field("state").is_in(states))
    }

    fn act_where(&mut self, tx: &mut Tx, action: &'static str, domain: Domain) -> Res<Done> {
        let Some(id) = self.any(tx, order::MODEL, domain)? else {
            return done("nothing");
        };
        tx.run_action(order::MODEL, action, &[id], &vals! {})?;
        done(action)
    }

    fn add_line(&mut self, tx: &mut Tx) -> Res<Done> {
        let Some(id) = self.order_in(tx, &["draft", "confirmed", "cancelled"])? else {
            return done("nothing");
        };
        let vals = self.line(tx)?.set("order_id", id);
        tx.create(line::MODEL, vals)?;
        done("add line")
    }

    fn some_line(&mut self, tx: &mut Tx) -> Res<Option<i64>> {
        self.any(tx, line::MODEL, field("kind").eq("item"))
    }

    fn change_quantity(&mut self, tx: &mut Tx) -> Res<Done> {
        let Some(id) = self.some_line(tx)? else {
            return done("nothing");
        };
        let product = tx.link(line::MODEL, id, "product_id")?.unwrap_or(0);
        let was = tx.dec(line::MODEL, id, "quantity")?;
        let mut quantity = self.quantity(tx, product)?;
        if self.chance.once_in(5) {
            quantity = tx.dec(line::MODEL, id, "delivered")?;
        }
        tx.set(line::MODEL, id, "quantity", quantity)?;
        done(if quantity < was { "lower" } else { "raise" })
    }

    fn change_product(&mut self, tx: &mut Tx) -> Res<Done> {
        let Some(id) = self.some_line(tx)? else {
            return done("nothing");
        };
        if self.chance.once_in(4) {
            tx.delete(line::MODEL, &[id])?;
            return done("delete line");
        }
        let product = self.chance.pick(&self.products);
        tx.set(line::MODEL, id, "product_id", product)?;
        done("change product")
    }

    fn change_price(&mut self, tx: &mut Tx) -> Res<Done> {
        let Some(id) = self.some_line(tx)? else {
            return done("nothing");
        };
        let price = self.percent(9000)?;
        tx.set(line::MODEL, id, "unit_price", price)?;
        done("change price")
    }

    fn serve(&mut self, tx: &mut Tx) -> Res<Done> {
        let open = field("kind")
            .eq("item")
            .and(field("is_goods").eq(false))
            .and(field("invoice_rule").eq("delivered"))
            .and(field("state").eq("confirmed"));
        let Some(id) = self.any(tx, line::MODEL, open)? else {
            return done("nothing");
        };
        let order = tx.link(line::MODEL, id, "order_id")?.unwrap_or(0);
        let quantity = Dec::from_int(i64::try_from(self.chance.below(9)).unwrap_or(0))?;
        let lines = vec![Cmd::Create(vals! { "id" => id, "quantity" => quantity })];
        tx.run_action(order::MODEL, "serve", &[order], &vals! { "lines" => lines })?;
        done("serve")
    }

    fn ship(&mut self, tx: &mut Tx) -> Res<Done> {
        let open = field("state").is_in(UNFINISHED);
        let Some(id) = self.any(tx, transfer::MODEL, open)? else {
            return done("nothing");
        };
        let mut entries = Vec::new();
        for entry in complete::planned(tx, id)? {
            let product = tx.link("stock.move", entry.move_id, "product_id")?;
            let quantity = match self.chance.below(5) {
                0 => continue,
                1 | 2 => entry.quantity,
                _ => self.quantity(tx, product.unwrap_or(0))?,
            };
            entries.push(Entry { quantity, ..entry });
        }
        let rest = if self.chance.once_in(4) {
            Rest::Drop
        } else {
            Rest::Later
        };
        let today = tx.today();
        complete::complete_with(tx, id, &entries, rest, today)?;
        done(if rest == Rest::Drop {
            "ship and drop"
        } else {
            "ship"
        })
    }

    fn send_back(&mut self, tx: &mut Tx) -> Res<Done> {
        // Also what came back, which then goes once more.
        let gone = field("state").eq("done").and(field("sale_id").is_set());
        let Some(id) = self.any(tx, transfer::MODEL, gone)? else {
            return done("nothing");
        };
        let mut parts = Vec::new();
        for id in tx.links(transfer::MODEL, id, "move_ids")? {
            if tx.text("stock.move", id, "state")? == "done" {
                let most = returns::returnable(tx, id)?;
                let product = tx.link("stock.move", id, "product_id")?;
                let part = self.quantity(tx, product.unwrap_or(0))?;
                parts.push((id, part.min(most)));
            }
        }
        returns::create(tx, id, &parts)?;
        done("send back")
    }

    fn cancel_transfer(&mut self, tx: &mut Tx) -> Res<Done> {
        let open = field("state").is_in(UNFINISHED);
        let Some(id) = self.any(tx, transfer::MODEL, open)? else {
            return done("nothing");
        };
        steps::cancel(tx, id)?;
        done("cancel transfer")
    }

    fn receive(&mut self, tx: &mut Tx) -> Res<Done> {
        let product = self.chance.pick(&self.products).unwrap_or(0);
        if tx.text("product.product", product, "type")? == "goods" {
            receive(tx, product, 40)?;
        }
        done("receive")
    }

    fn invoice(&mut self, tx: &mut Tx) -> Res<Done> {
        let due = field("invoice_state")
            .is_in(["due", "refund"])
            .and(field("is_closed").eq(false));
        let all = tx.search(order::MODEL, due)?;
        let mut ids = Vec::new();
        for _ in 0..self.chance.below(3).saturating_add(1) {
            if let Some(id) = self.chance.pick(&all)
                && !ids.contains(&id)
            {
                ids.push(id);
            }
        }
        if ids.is_empty() {
            return done("nothing");
        }
        let made = tx.run_action(order::MODEL, "invoice", &ids, &vals! {})?;
        if matches!(made, Outcome::Dialog { .. }) {
            return done("asked for the amount");
        }
        let name = if ids.len() > 1 {
            "invoice many"
        } else {
            "invoice"
        };
        Ok(Done { name, billed: ids })
    }

    fn invoice_some(&mut self, tx: &mut Tx) -> Res<Done> {
        let due = field("invoice_state").eq("due");
        let Some(id) = self.any(tx, order::MODEL, due)? else {
            return done("nothing");
        };
        let mut lines = Vec::new();
        for (own, open) in billing::due(tx, id)?.wants {
            if tx.text(line::MODEL, own, "invoice_rule")? == "amount" {
                let step = tx.sudo(|tx| tx.dec(line::MODEL, own, "currency_id.rounding"))?;
                let part = match self.chance.below(3) {
                    0 => open,
                    _ => open.mul_div(self.percent(100)?, Dec::from(100))?,
                };
                let part = part.round_step(step, mbase::Round::Down)?;
                lines.push(Cmd::Create(vals! { "id" => own, "amount" => part }));
                continue;
            }
            let quantity = match self.chance.below(4) {
                0 => continue,
                1 => open,
                _ => {
                    let product = tx.link(line::MODEL, own, "product_id")?;
                    self.quantity(tx, product.unwrap_or(0))?.min(open)
                }
            };
            lines.push(Cmd::Create(vals! { "id" => own, "quantity" => quantity }));
        }
        let args = vals! { "lines" => lines, "takes_deposits" => self.chance.once_in(3) };
        tx.run_action(order::MODEL, "invoice_some", &[id], &args)?;
        Ok(Done {
            name: "invoice some",
            billed: vec![id],
        })
    }

    fn deposit(&mut self, tx: &mut Tx) -> Res<Done> {
        let Some(id) = self.order_in(tx, &["confirmed"])? else {
            return done("nothing");
        };
        let args = if self.chance.once_in(2) {
            vals! { "percent" => self.percent(60)? }
        } else {
            let most = billing::most(tx, id)?;
            let part = most.mul_div(self.percent(100)?, Dec::from(100))?;
            vals! { "amount" => part.round_digits(0)? }
        };
        let before = check::gap(tx, id)?;
        tx.run_action(order::MODEL, "deposit", &[id], &args)?;
        // It is exactly what was asked for. What earlier invoices are off is up to the next one with goods.
        if check::gap(tx, id)? != before {
            return Err(Error::Bug(format!("the down payment of order {id} is off")));
        }
        done("deposit")
    }

    fn on_entry(&mut self, tx: &mut Tx, action: &'static str, state: &str) -> Res<Done> {
        let own = field("state")
            .eq(state)
            .and(field("sale_order_ids").is_set());
        let Some(id) = self.any(tx, entry::MODEL, own)? else {
            return done("nothing");
        };
        tx.run_action(entry::MODEL, action, &[id], &vals! {})?;
        done(match action {
            "post" => "post",
            "cancel" => "cancel invoice",
            _ => "unpost",
        })
    }

    fn refund(&mut self, tx: &mut Tx) -> Res<Done> {
        let posted = field("state")
            .eq("posted")
            .and(field("kind").eq("sale_invoice"))
            .and(field("sale_order_ids").is_set())
            .and(field("reversed_id").is_empty());
        let Some(id) = self.any(tx, entry::MODEL, posted)? else {
            return done("nothing");
        };
        let back = field("reversed_id")
            .eq(id)
            .and(field("state").ne("cancelled"));
        if tx.count(entry::MODEL, back)? > 0 {
            return done("nothing");
        }
        let mode = if self.chance.once_in(2) {
            "now"
        } else {
            "draft"
        };
        tx.run_action(entry::MODEL, "reverse", &[id], &vals! { "mode" => mode })?;
        done("refund")
    }
}

/// Delivers, serves and invoices everything that is still open, until nothing is left. Then every order that has all its
/// goods has been invoiced to the last won.
pub fn finish(tx: &mut Tx, products: &[i64]) -> Res<usize> {
    for product in products {
        if tx.text("product.product", *product, "type")? == "goods" {
            receive(tx, *product, 5000)?;
        }
    }
    let mut complete = 0usize;
    for id in tx.search(order::MODEL, field("state").eq("confirmed"))? {
        if tx.flag(order::MODEL, id, "is_locked")? {
            order::unlock(tx, id)?;
        }
        if tx.flag(order::MODEL, id, "is_closed")? {
            tx.run_action(order::MODEL, "reopen", &[id], &vals! {})?;
        }
        if tx.flag(order::MODEL, id, "has_missing")? {
            tx.run_action(order::MODEL, "replan", &[id], &vals! {})?;
        }
        let open = field("sale_id")
            .eq(id)
            .and(field("state").is_in(UNFINISHED));
        let today = tx.today();
        for transfer in tx.search(transfer::MODEL, open)? {
            let result = tx.attempt(|tx| complete::complete(tx, transfer, today));
            // Two returns that were both begun may be more together than what went out.
            let is_return = tx
                .link(transfer::MODEL, transfer, "return_of_id")?
                .is_some();
            match result {
                Err(Error::Invalid(_)) if is_return => steps::cancel(tx, transfer)?,
                result => result?,
            }
        }
        let mut is_whole = true;
        for own in tx.links(order::MODEL, id, "line_ids")? {
            let quantity = tx.dec(line::MODEL, own, "quantity")?;
            let is_served = tx.text(line::MODEL, own, "kind")? == "item"
                && !tx.flag(line::MODEL, own, "is_goods")?;
            if is_served {
                tx.set(line::MODEL, own, "served", quantity)?;
            } else if tx.text(line::MODEL, own, "invoice_rule")? != "ordered" {
                is_whole &= tx.dec(line::MODEL, own, "delivered")? == quantity;
            }
        }
        for _ in 0..3 {
            let state = tx.text(order::MODEL, id, "invoice_state")?;
            if state == "due" || state == "refund" {
                // The button asks how much of the lines that are invoiced by their amount.
                let bill = billing::due(tx, id)?;
                billing::create(tx, &[bill])?;
            }
        }
        // An order without quantities has nothing to invoice, whatever rounding left of its refunds.
        let state = tx.text(order::MODEL, id, "invoice_state")?;
        if state == "due" || state == "refund" {
            return Err(Error::Bug(format!("order {id} never ends: {state}")));
        }
        if state == "done" {
            let goal = order::goal(tx, id)?;
            let invoiced = tx.dec(order::MODEL, id, "invoiced_total")?;
            let gap = check::gap(tx, id)?;
            if goal != invoiced.sub(gap)? {
                return Err(Error::Bug(format!("order {id}: {invoiced} of {goal}")));
            }
            if is_whole && goal != tx.dec(order::MODEL, id, "total")? {
                return Err(Error::Bug(format!("order {id}: {goal} is not its total")));
            }
            if !tx.dec(order::MODEL, id, "deposit_open")?.is_zero() {
                return Err(Error::Bug(format!("order {id} keeps a down payment")));
            }
            complete = complete.saturating_add(1);
        }
    }
    Ok(complete)
}
