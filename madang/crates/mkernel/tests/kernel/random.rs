//! Random work, after which everything stored has to be what a computation from scratch gives.

use crate::shop::{Shop, dec};
use mbase::{Dec, Error, Res, Round};
use mkernel::*;

/// Repeatable random numbers (xorshift).
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    pub fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 >> 33)
            .unwrap_or(0)
            .checked_rem(limit)
            .unwrap_or(0)
    }

    pub fn one_in(&mut self, times: usize) -> bool {
        self.below(times) == 0
    }

    pub fn number(&mut self, limit: usize) -> i32 {
        i32::try_from(self.below(limit)).unwrap_or(0)
    }

    pub fn pick(&mut self, ids: &[i64]) -> Option<i64> {
        ids.get(self.below(ids.len())).copied()
    }

    pub fn some(&mut self, ids: &[i64]) -> Vec<i64> {
        ids.iter().copied().filter(|_| self.one_in(3)).collect()
    }
}

fn all(tx: &mut Tx, model: &str) -> Res<Vec<i64>> {
    tx.page(model, &Query::new(Domain::All).archived())
}

fn random_line(tx: &mut Tx, dice: &mut Dice) -> Res<Vals> {
    let products = all(tx, "shop.product")?;
    let mut vals = vals! { "product_id" => dice.pick(&products), "quantity" => dice.number(9) };
    if dice.one_in(3) {
        vals.put("price", dice.number(5000));
    }
    if dice.one_in(3) {
        vals.put("sequence", dice.number(30));
    }
    Ok(vals)
}

/// One random change. It may be refused, but must not find a mistake in the program.
pub fn random_step(tx: &mut Tx, dice: &mut Dice) -> Res<()> {
    let partners = all(tx, "shop.partner")?;
    let tags = all(tx, "shop.tag")?;
    let orders = all(tx, "shop.order")?;
    let lines = all(tx, "shop.line")?;
    let products = all(tx, "shop.product")?;
    let (partner, tag) = (dice.pick(&partners), dice.pick(&tags));
    let (order, line) = (dice.pick(&orders), dice.pick(&lines));
    match dice.below(24) {
        0 | 1 => {
            let above = partner.filter(|_| dice.one_in(2));
            let name = format!("거래처 {}", dice.below(50));
            let vals =
                vals! { "name" => name, "parent_id" => above, "tag_ids" => dice.some(&tags) };
            tx.create("shop.partner", vals)?;
        }
        2 => {
            let vals = vals! { "name" => format!("표 {}", dice.below(9)), "partner_ids" => dice.some(&partners) };
            tx.create("shop.tag", vals)?;
        }
        3..=6 => {
            let mut commands = Vec::new();
            for _ in 0..dice.below(5) {
                commands.push(Cmd::Create(random_line(tx, dice)?));
            }
            tx.create(
                "shop.order",
                vals! { "partner_id" => partner, "line_ids" => commands },
            )?;
        }
        7 => {
            let name = format!("상품 {}", dice.below(50));
            let currency = tx.find("shop.currency", Domain::All)?;
            let vals =
                vals! { "name" => name, "price" => dice.number(9000), "currency_id" => currency };
            tx.create("shop.product", vals)?;
        }
        8 => {
            let member = vals! { "name" => "회원", "card" => format!("{}", dice.below(30)) };
            tx.create("shop.member", member)?;
        }
        _ => match (order, line, partner, tag) {
            (Some(order), Some(line), Some(partner), Some(tag)) => {
                let ids = [order, line, partner, tag];
                change_something(
                    tx,
                    dice,
                    ids,
                    [&orders, &lines, &partners, &tags, &products],
                )?;
            }
            _ => return Ok(()),
        },
    }
    Ok(())
}

fn change_something(tx: &mut Tx, dice: &mut Dice, ids: [i64; 4], all: [&[i64]; 5]) -> Res<()> {
    let [order, line, partner, tag] = ids;
    let [orders, lines, partners, tags, products] = all;
    match dice.below(17) {
        0 | 1 => tx.write(
            "shop.line",
            &dice.some(lines),
            vals! { "quantity" => dice.number(9) },
        ),
        2 => {
            let vals = random_line(tx, dice)?;
            tx.write("shop.line", &[line], vals)
        }
        3 => tx.set("shop.line", line, "order_id", dice.pick(orders)),
        4 => tx.delete("shop.line", &dice.some(lines)),
        5 => tx.delete("shop.order", &[order]),
        6 => tx.delete("shop.partner", &[partner]),
        7 => tx.delete("shop.tag", &[tag]),
        8 => tx.set("shop.partner", partner, "parent_id", dice.pick(partners)),
        9 => tx.set(
            "shop.partner",
            partner,
            "name",
            format!("이름 {}", dice.below(50)),
        ),
        10 => tx.set("shop.partner", partner, "tag_ids", dice.some(tags)),
        11 => tx.set("shop.tag", tag, "partner_ids", dice.some(partners)),
        12 => {
            let own = tx.links("shop.order", order, "line_ids")?;
            let mut commands = vec![Cmd::Create(random_line(tx, dice)?)];
            commands.push(Cmd::Update(-1, vals! { "quantity" => 2 }));
            if let Some(own) = dice.pick(&own) {
                commands.push(if dice.one_in(2) {
                    Cmd::Delete(own)
                } else {
                    Cmd::Update(own, random_line(tx, dice)?)
                });
            }
            commands.push(Cmd::Link(line));
            tx.set("shop.order", order, "line_ids", commands)
        }
        13 => tx
            .copy("shop.order", order, vals! { "partner_id" => partner })
            .map(|_| ()),
        14 => {
            let actions = tx.actions("shop.order", order)?;
            match actions.first() {
                Some(action) => {
                    let name = action.name.clone();
                    tx.run_action("shop.order", &name, &[order], &vals! {})
                        .map(|_| ())
                }
                None => Ok(()),
            }
        }
        15 => match dice.pick(products) {
            Some(product) => tx.set("shop.product", product, "active", dice.one_in(2)),
            None => Ok(()),
        },
        _ => {
            let change =
                vals! { "line_ids" => vec![Cmd::Create(random_line(tx, dice)?)], "note" => "초안" };
            let seen = tx.int("shop.order", order, "write_seq")?;
            let draft = tx.draft("shop.order", Some(order), vals! {}, change, &["total"])?;
            tx.save("shop.order", Some(order), seen, draft.edits)?;
            let total = tx.get("shop.order", order, "total")?;
            assert_eq!(
                draft.values.get("total"),
                Some(&total),
                "a draft shows what saving gives"
            );
            Ok(())
        }
    }
}

/// The totals once more, without the kernel's computations.
fn check_totals(tx: &mut Tx) -> Res<()> {
    for order in all(tx, "shop.order")? {
        let mut total = Dec::ZERO;
        let mut quantity = Dec::ZERO;
        let lines = tx.search("shop.line", field("order_id").eq(order))?;
        let count = i64::try_from(lines.len()).unwrap_or(0);
        for line in lines {
            let (each, price) = (
                tx.dec("shop.line", line, "quantity")?,
                tx.dec("shop.line", line, "price")?,
            );
            total = total.add(each.mul(price)?.round_step(dec(1), Round::HalfUp)?)?;
            quantity = quantity.add(each)?;
        }
        assert_eq!(tx.dec("shop.order", order, "total")?, total);
        assert_eq!(tx.dec("shop.order", order, "quantity")?, quantity);
        assert_eq!(tx.int("shop.order", order, "line_count")?, count);
        assert_eq!(
            tx.flag("shop.order", order, "is_big")?,
            count >= 3 || total >= dec(100_000)
        );
        let partner = tx.text("shop.order", order, "partner_id.name")?;
        assert_eq!(tx.text("shop.order", order, "partner_name")?, partner);
    }
    for partner in all(tx, "shop.partner")? {
        let mut names = Vec::new();
        let mut here = Some(partner);
        while let Some(id) = here {
            names.insert(0, tx.text("shop.partner", id, "name")?);
            here = tx.link("shop.partner", id, "parent_id")?;
        }
        assert_eq!(
            tx.text("shop.partner", partner, "full_name")?,
            names.join(" / ")
        );
        let family = Query::new(field("root_id").eq(partner)).archived();
        let size = tx.page("shop.partner", &family)?.len();
        assert_eq!(
            tx.int("shop.partner", partner, "family_size")?,
            i64::try_from(size).unwrap_or(0)
        );
    }
    for tag in all(tx, "shop.tag")? {
        let mut partners = Vec::new();
        for partner in all(tx, "shop.partner")? {
            if tx.links("shop.partner", partner, "tag_ids")?.contains(&tag) {
                partners.push(partner);
            }
        }
        assert_eq!(
            tx.int("shop.tag", tag, "partner_count")?,
            i64::try_from(partners.len()).unwrap_or(0)
        );
    }
    Ok(())
}

fn play(seed: u64, rounds: usize) {
    let mut shop = Shop::new().unwrap_or_else(|error| panic!("{error}"));
    let mut dice = Dice::new(seed);
    for round in 0..rounds {
        let before = shop.dump().unwrap_or_default();
        let give_up = dice.one_in(6);
        let result = shop.run(|tx| {
            for _ in 0..=dice.below(4) {
                let state = (tx.dump()?, format!("{:?}", tx.savepoint()));
                let take_back = dice.one_in(5);
                let step = tx.attempt(|tx| {
                    random_step(tx, &mut dice)?;
                    if take_back {
                        return Err(Error::Invalid("take back".to_string()));
                    }
                    Ok(())
                });
                match step {
                    Ok(()) => {}
                    Err(Error::Bug(text)) => return Err(Error::Bug(text)),
                    Err(_) => {
                        assert_eq!((tx.dump()?, format!("{:?}", tx.savepoint())), state);
                    }
                }
                // Reading in the middle computes some of what is due and must not change the result.
                if dice.one_in(3) {
                    check_totals(tx)?;
                }
            }
            if give_up {
                return Err(Error::Invalid("give up".to_string()));
            }
            Ok(())
        });
        match result {
            Ok(()) => {}
            Err(Error::Bug(text)) => panic!("seed {seed} round {round}: {text}"),
            Err(_) => assert_eq!(shop.dump().unwrap_or_default(), before),
        }
        if let Err(error) = shop.db.audit() {
            panic!("seed {seed} round {round}: {error}");
        }
        if let Err(error) = shop.run(check_totals) {
            panic!("seed {seed} round {round}: {error}");
        }
    }
}

#[test]
fn random_work_ends_like_a_computation_from_scratch() {
    for seed in 1..=12 {
        play(seed, 60);
    }
}

#[test]
#[ignore = "takes about a minute, for changes to the kernel itself"]
fn a_lot_of_random_work() {
    for seed in 100..=300 {
        play(seed, 100);
    }
}

const COLUMNS: [&str; 6] = [
    "total",
    "partner_email",
    "line_ids.product_id",
    "line_ids.quantity",
    "line_ids.price",
    "line_ids.subtotal",
];

/// What a user might do next on the form of an order.
fn random_edit(dice: &mut Dice, ids: [&[i64]; 2], lines: &[DraftLine]) -> Vals {
    let [partners, products] = ids;
    let mut commands = Vec::new();
    for _ in 0..dice.below(4) {
        let new = vals! { "product_id" => dice.pick(products), "quantity" => dice.number(9) };
        let known = lines.get(dice.below(lines.len())).map(|line| line.id);
        commands.push(match (dice.below(9), known) {
            (0..=2, _) | (_, None) => Cmd::Create(new),
            (3 | 4, Some(line)) => Cmd::Update(line, vals! { "quantity" => dice.number(9) }),
            (5, Some(line)) => Cmd::Update(line, vals! { "price" => dice.number(9000) }),
            (6, Some(line)) => Cmd::Update(line, new),
            (7, Some(line)) => Cmd::Delete(line),
            (_, Some(line)) if dice.one_in(4) => {
                Cmd::Set(vec![line].into_iter().filter(|line| *line > 0).collect())
            }
            _ => Cmd::Create(new),
        });
        // Whatever comes after a deleted line in the same change must not refer to it.
        if !matches!(commands.last(), Some(Cmd::Create(_) | Cmd::Update(..))) {
            break;
        }
    }
    let mut vals = vals! { "line_ids" => commands };
    if dice.one_in(3) {
        vals.put("partner_id", dice.pick(partners));
    }
    vals
}

/// Several changes on a form, each building on the edits of the one before, and then the button to save it.
fn fill_in_a_form(shop: &mut Shop, clerk: &Ctx, dice: &mut Dice, id: Option<i64>) -> Res<i64> {
    let partners = [shop.kim, shop.lee];
    let products = [shop.tea, shop.cup];
    let before = shop.dump()?;
    let seen = match id {
        Some(id) => shop.run(|tx| tx.int("shop.order", id, "write_seq"))?,
        None => 0,
    };
    let start = id.map_or(vals! { "partner_id" => shop.kim }, |_| vals! {});
    let mut step = shop.db.run(clerk, |tx| {
        tx.draft("shop.order", id, vals! {}, start, &COLUMNS)
    })?;
    for _ in 0..=dice.below(4) {
        let change = random_edit(dice, [&partners, &products], &step.lines["line_ids"]);
        step = shop.db.run(clerk, |tx| {
            tx.draft("shop.order", id, step.edits, change, &COLUMNS)
        })?;
        assert_eq!(shop.dump()?, before, "a draft leaves nothing");
    }
    let edits = step.edits.clone();
    let id = shop
        .db
        .run(clerk, |tx| tx.save("shop.order", id, seen, edits))?;
    shop.db.run(clerk, |tx| {
        let lines = tx.links("shop.order", id, "line_ids")?;
        assert_eq!(lines.len(), step.lines["line_ids"].len());
        for path in ["total", "partner_email"] {
            assert_eq!(step.values[path], tx.get("shop.order", id, path)?, "{path}");
        }
        for (line, drafted) in lines.iter().zip(&step.lines["line_ids"]) {
            for (column, value) in &drafted.values {
                assert_eq!(value, &tx.get("shop.line", *line, column)?, "{column}");
            }
        }
        Ok(())
    })?;
    Ok(id)
}

#[test]
fn saving_a_form_gives_what_it_showed() {
    for seed in 1..=40 {
        let mut shop = Shop::new().unwrap_or_else(|error| panic!("{error}"));
        let clerk = Ctx::user(shop.user("clerk", &["shop.clerk"]).unwrap_or(0));
        let mut dice = Dice::new(seed);
        let mut id = None;
        for round in 0..6 {
            match fill_in_a_form(&mut shop, &clerk, &mut dice, id) {
                Ok(saved) => id = Some(saved),
                Err(error) => panic!("seed {seed} round {round}: {error}"),
            }
        }
        if let Err(error) = shop.db.audit() {
            panic!("seed {seed}: {error}");
        }
    }
}
