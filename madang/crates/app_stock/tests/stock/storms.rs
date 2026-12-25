//! Long random days in a warehouse. After every step, everything that `check::invariants` promises has to hold, and
//! whatever is refused has to be refused with words for the user.

use crate::chance::Chance;
use crate::setup::{dec, empty, tracked, warehouse};
use app_stock::complete::{self, Entry, Rest};
use app_stock::plan::{self, Plan, Want};
use app_stock::transfer::Kind;
use app_stock::{check, count, returns, shift, steps, value};
use mbase::{Dec, Error, Res};
use mkernel::*;
use std::collections::{BTreeMap, BTreeSet};

struct Storm {
    chance: Chance,
    products: Vec<i64>,
    /// Where goods can lie.
    places: Vec<i64>,
    /// Lines of orders, with how much each one wants.
    orders: BTreeMap<i64, (i64, Dec)>,
    next_lot: usize,
}

const UNFINISHED: [&str; 4] = ["draft", "waiting", "partial", "ready"];

impl Storm {
    fn begin(tx: &mut Tx, seed: u64) -> Res<Storm> {
        let mut products = Vec::new();
        for name in ["펜", "종이"] {
            products.push(tx.create("product.product", vals! { "name" => name, "cost" => 70 })?);
        }
        let kilogram = tx.xid("base.unit/kg")?;
        let vals = vals! { "name" => "완충재", "unit_id" => kilogram, "cost" => dec("3.3")? };
        products.push(tx.create("product.product", vals)?);
        products.push(tracked(tx, "잉크", "lot")?);
        products.push(tracked(tx, "프린터", "serial")?);
        let vals = vals! { "name" => "끈", "is_stocked" => false };
        products.push(tx.create("product.product", vals)?);
        let own = warehouse(tx)?;
        let stock = app_stock::warehouse::stock(tx, own)?;
        let mut places = vec![stock];
        for name in ["선반 1", "선반 2"] {
            let vals = vals! { "name" => name, "parent_id" => stock };
            places.push(tx.create("stock.location", vals)?);
        }
        let mut orders = BTreeMap::new();
        for product in &products {
            for name in ["첫 주문", "둘째 주문"] {
                let line = tx.create("test.line", vals! { "name" => name })?;
                orders.insert(line, (*product, Dec::ZERO));
            }
        }
        Ok(Storm {
            chance: Chance::new(seed),
            products,
            places,
            orders,
            next_lot: 0,
        })
    }

    fn quantity(&mut self, tx: &mut Tx, product: i64) -> Res<Dec> {
        let whole = Dec::from_int(i64::try_from(self.chance.below(9)).unwrap_or(0))?;
        let step = tx.dec("product.product", product, "unit_id.step")?;
        if step == Dec::ONE {
            return whole.add(Dec::ONE);
        }
        let part = Dec::from_int(i64::try_from(self.chance.below(1000)).unwrap_or(0))?;
        whole.add(part.mul(step)?)
    }

    fn any(&mut self, tx: &mut Tx, model: &str, domain: Domain) -> Res<Option<i64>> {
        let found = tx.search(model, domain)?;
        Ok(self.chance.pick(&found))
    }

    fn step(&mut self, tx: &mut Tx) -> Res<&'static str> {
        match self.chance.below(16) {
            0 | 1 => self.receive(tx),
            2 => self.plan(tx),
            3 | 4 => self.complete(tx),
            5..=7 => self.complete_some(tx),
            8 => self.send_back(tx),
            9 => self.cancel(tx),
            10 => self.shift(tx),
            11 => self.count(tx),
            12 | 13 => self.order(tx),
            14 => self.claim(tx),
            _ => self.revalue(tx),
        }
    }

    fn wants(&mut self, tx: &mut Tx) -> Res<Vec<Want>> {
        let mut wants = Vec::new();
        for _ in 0..self.chance.below(3).saturating_add(1) {
            let product = self.chance.pick(&self.products).unwrap_or(0);
            let quantity = self.quantity(tx, product)?;
            let mut unit = tx.link("product.product", product, "unit_id")?.unwrap_or(0);
            if unit == tx.xid("base.unit/piece")? && self.chance.once_in(3) {
                unit = tx.xid("base.unit/dozen")?;
            }
            wants.push(Want {
                product,
                quantity,
                unit,
                set: Vals::new(),
            });
        }
        Ok(wants)
    }

    fn receive(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let mut wants = self.wants(tx)?;
        for want in &mut wants {
            let cost = self.quantity(tx, want.product)?.mul(dec("13.7")?)?;
            want.set.put("unit_cost", cost);
        }
        let plan = self.planned(tx, Kind::In, wants)?;
        plan::create(tx, &plan)?;
        Ok("receive")
    }

    fn plan(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let wants = self.wants(tx)?;
        let kind = if self.chance.once_in(3) {
            Kind::Internal
        } else {
            Kind::Out
        };
        let mut plan = self.planned(tx, kind, wants)?;
        if kind == Kind::Internal {
            plan.set.put("source_id", self.chance.pick(&self.places));
            plan.set.put("target_id", self.chance.pick(&self.places));
        }
        plan::create(tx, &plan)?;
        Ok("plan")
    }

    fn planned(&mut self, tx: &mut Tx, kind: Kind, wants: Vec<Want>) -> Res<Plan> {
        let days = i32::try_from(self.chance.below(20)).unwrap_or(0);
        Ok(Plan {
            kind,
            warehouse: warehouse(tx)?,
            partner: None,
            date: tx.today().add_days(days)?,
            origin: String::new(),
            set: Vals::new(),
            wants,
        })
    }

    /// Lots of goods that arrive: new ones, or any for goods that are there.
    fn lots(&mut self, tx: &mut Tx, id: i64, quantity: Dec) -> Res<Vec<(String, Dec)>> {
        let product = tx.link("stock.move", id, "product_id")?.unwrap_or(0);
        let is_arriving = !tx.flag("stock.move", id, "source_id.is_counted")?;
        let tracking = tx.text("product.product", product, "tracking")?;
        if tracking == "none" || (!is_arriving && !self.chance.once_in(3)) {
            return Ok(Vec::new());
        }
        let mut names = Vec::new();
        for lot in tx.search("stock.lot", field("product_id").eq(product))? {
            names.push(tx.label("stock.lot", lot)?);
        }
        let mut lots: Vec<(String, Dec)> = Vec::new();
        let mut left = quantity;
        while left.is_positive() {
            let part = if tracking == "serial" { Dec::ONE } else { left };
            let name = if is_arriving && !self.chance.once_in(4) {
                self.next_lot = self.next_lot.saturating_add(1);
                format!("N{}", self.next_lot)
            } else {
                let place = self.chance.below(names.len());
                names.get(place).cloned().unwrap_or("없음".to_string())
            };
            lots.push((name, part));
            left = left.sub(part)?;
        }
        Ok(lots)
    }

    fn unfinished(&mut self, tx: &mut Tx) -> Res<Option<i64>> {
        let open = field("state").is_in(UNFINISHED);
        self.any(tx, "stock.transfer", open)
    }

    fn complete(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let Some(transfer) = self.unfinished(tx)? else {
            return Ok("nothing");
        };
        let mut entries = complete::planned(tx, transfer)?;
        for entry in &mut entries {
            if entry.lots.is_empty() {
                entry.lots = self.lots(tx, entry.move_id, entry.quantity)?;
            }
        }
        let today = tx.today();
        complete::complete_with(tx, transfer, &entries, Rest::Later, today)?;
        Ok("complete")
    }

    /// Too little, too much, or none of it.
    fn complete_some(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let Some(transfer) = self.unfinished(tx)? else {
            return Ok("nothing");
        };
        let mut entries = Vec::new();
        for entry in complete::planned(tx, transfer)? {
            let product = tx.link("stock.move", entry.move_id, "product_id")?;
            let quantity = match self.chance.below(4) {
                0 => continue,
                1 => tx.dec("stock.move", entry.move_id, "reserved")?,
                _ => self.quantity(tx, product.unwrap_or(0))?,
            };
            entries.push(Entry {
                move_id: entry.move_id,
                quantity,
                lots: self.lots(tx, entry.move_id, quantity)?,
            });
        }
        let rest = if self.chance.once_in(3) {
            Rest::Drop
        } else {
            Rest::Later
        };
        let today = tx.today();
        complete::complete_with(tx, transfer, &entries, rest, today)?;
        Ok("complete some")
    }

    fn send_back(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let done = field("state")
            .eq("done")
            .and(field("kind").is_in(["in", "out"]));
        let Some(transfer) = self.any(tx, "stock.transfer", done)? else {
            return Ok("nothing");
        };
        let mut parts = Vec::new();
        for id in tx.links("stock.transfer", transfer, "move_ids")? {
            if tx.text("stock.move", id, "state")? == "done" {
                let most = returns::returnable(tx, id)?;
                let product = tx.link("stock.move", id, "product_id")?;
                let part = self.quantity(tx, product.unwrap_or(0))?;
                parts.push((id, part.min(most)));
            }
        }
        returns::create(tx, transfer, &parts)?;
        Ok("send back")
    }

    fn cancel(&mut self, tx: &mut Tx) -> Res<&'static str> {
        if let Some(transfer) = self.unfinished(tx)? {
            steps::cancel(tx, transfer)?;
        }
        Ok("cancel")
    }

    fn shift(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let Some(quant) = self.any(tx, "stock.quant", Domain::All)? else {
            return Ok("nothing");
        };
        let product = tx.link("stock.quant", quant, "product_id")?;
        let quantity = self.quantity(tx, product.unwrap_or(0))?;
        let there = tx.dec("stock.quant", quant, "quantity")?;
        let target = if self.chance.once_in(3) {
            app_stock::location::scrap(tx)?
        } else {
            self.chance.pick(&self.places).unwrap_or(0)
        };
        let today = tx.today();
        shift::shift(tx, quant, target, quantity.min(there), today, "정리")?;
        Ok("shift")
    }

    /// Somebody counts, and what he found is posted now or later.
    fn count(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let place = self.chance.pick(&self.places).unwrap_or(0);
        for id in count::plan(tx, place)? {
            if self.chance.once_in(2) {
                let product = tx.link("stock.count", id, "product_id")?;
                let product = product.unwrap_or(0);
                let is_serial = tx.text("product.product", product, "tracking")? == "serial";
                let found = if is_serial {
                    Dec::ZERO
                } else {
                    self.quantity(tx, product)?
                };
                count::enter(tx, id, found)?;
            }
        }
        let counted = field("state").eq("counted");
        if let Some(id) = self.any(tx, "stock.count", counted)? {
            let today = tx.today();
            count::post(tx, id, today)?;
        }
        Ok("count")
    }

    /// An order is confirmed, changed or cancelled.
    fn order(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let lines: Vec<i64> = self.orders.keys().copied().collect();
        if self.chance.once_in(6) {
            let line = self.chance.pick(&lines).unwrap_or(0);
            plan::cancel_open(tx, "order_line_id", &[line])?;
            let open = field("order_line_id")
                .eq(line)
                .and(field("state").is_in(UNFINISHED));
            assert_eq!(tx.count("stock.move", open)?, 0);
            return Ok("cancel order");
        }
        let start = self.chance.below(lines.len());
        let mut wants = Vec::new();
        let mut changed = Vec::new();
        for line in lines.iter().skip(start).take(2) {
            let (product, _) = self.orders.get(line).copied().unwrap_or((0, Dec::ZERO));
            let quantity = self.quantity(tx, product)?;
            changed.push((*line, product, quantity));
            wants.push(Want {
                product,
                quantity,
                unit: tx.link("product.product", product, "unit_id")?.unwrap_or(0),
                set: vals! { "order_line_id" => *line },
            });
        }
        let plan = self.planned(tx, Kind::Out, wants)?;
        plan::cover(tx, &plan, "order_line_id")?;
        // As often as one likes.
        assert_eq!(plan::cover(tx, &plan, "order_line_id")?, None);
        for (line, product, quantity) in changed {
            assert_eq!(covered(tx, line)?, quantity.max(sent(tx, line)?));
            self.orders.insert(line, (product, quantity));
        }
        Ok("order")
    }

    fn claim(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let short = field("state")
            .is_in(["waiting", "partial"])
            .and(field("kind").ne("in"));
        if let Some(transfer) = self.any(tx, "stock.transfer", short)? {
            tx.run_action("stock.transfer", "claim", &[transfer], &Vals::new())?;
        }
        Ok("claim")
    }

    fn revalue(&mut self, tx: &mut Tx) -> Res<&'static str> {
        let company = tx.xid("base.company")?;
        if self.chance.once_in(2) {
            let is_allowed = tx.flag("res.company", company, "allows_negative")?;
            tx.set("res.company", company, "allows_negative", !is_allowed)?;
            return Ok("allow");
        }
        let product = self.chance.pick(&self.products).unwrap_or(0);
        let cost = self.quantity(tx, product)?.mul(dec("9.13")?)?;
        let today = tx.today();
        tx.in_company(Some(company), |tx| {
            value::revalue(tx, product, cost, today, "시세")
        })?;
        Ok("revalue")
    }
}

/// What went for the line of an order, without returns.
fn sent(tx: &mut Tx, line: i64) -> Res<Dec> {
    let done = field("order_line_id")
        .eq(line)
        .and(field("state").eq("done"))
        .and(field("return_of_id").is_empty());
    let done = tx.search("stock.move", done)?;
    tx.sum("stock.move", &done, "done")
}

/// What went and what is still planned to go.
fn covered(tx: &mut Tx, line: i64) -> Res<Dec> {
    let open = field("order_line_id")
        .eq(line)
        .and(field("state").is_in(UNFINISHED))
        .and(field("return_of_id").is_empty());
    let open = tx.search("stock.move", open)?;
    sent(tx, line)?.add(tx.sum("stock.move", &open, "needed")?)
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
fn storm(seed: u64, steps: usize) -> Res<BTreeSet<&'static str>> {
    let mut db = empty()?;
    let mut storm = db.run(&Ctx::system(), |tx| Storm::begin(tx, seed))?;
    let mut done = BTreeSet::new();
    for number in 0..steps {
        let place = format!("seed {seed}, step {number}");
        let name = match db.run(&Ctx::system(), |tx| blow(tx, &mut storm)) {
            Ok(name) => name,
            // This one is for changes of a state that the rules don't know, which is never the user's mistake.
            Err(Error::Invalid(text)) if !text.contains("현재 상태") => "refused",
            Err(error) => return Err(Error::Bug(format!("{place}: {error:?}"))),
        };
        db.run(&Ctx::system(), check::invariants)
            .map_err(|error| Error::Bug(format!("{place}, {name}: {error:?}")))?;
        done.insert(name);
    }
    db.audit()?;
    Ok(done)
}

/// Several of them, which together have to have done everything and not only been refused.
fn storms(seeds: std::ops::Range<u64>) -> Res<()> {
    let mut all = BTreeSet::new();
    for seed in seeds {
        all.extend(storm(seed, 150)?);
    }
    for name in [
        "receive",
        "plan",
        "complete",
        "complete some",
        "send back",
        "cancel",
        "shift",
        "count",
        "order",
        "cancel order",
        "claim",
        "revalue",
        "allow",
    ] {
        assert!(all.contains(name), "{name} never worked: {all:?}");
    }
    Ok(())
}

#[test]
fn a_first_storm() -> Res<()> {
    storms(0..15)
}

#[test]
fn a_second_storm() -> Res<()> {
    storms(100..115)
}

#[test]
fn a_third_storm() -> Res<()> {
    storms(200..215)
}
