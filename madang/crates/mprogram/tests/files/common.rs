//! A program with the module of the guide, and something to give away.
use app_stock::{check, complete, plan, transfer, value, warehouse};
use mbase::{Dec, Res};
use mkernel::{Ctx, Outcome, Registry, Tx, Vals, vals};
use mpackage::declare::{self, Base, Found};
use mprogram::standard;
use mui::testing::{open_with, user};
use mui::{App, Channels};

pub const SAMPLES: &str = include_str!("samples.mod");
pub const GIFT: &str = "samples.gift";
/// The first line of what the button does.
pub const START: &str = "    require count(this.line_ids) > 0 else \"보낼 품목을 적으십시오.\"\n";

pub fn load(files: &[&str]) -> Found<(Registry, Channels)> {
    let texts: Vec<String> = files.iter().map(|text| text.to_string()).collect();
    let names = standard::names_of(standard::MODULES).unwrap();
    let base = Base {
        modules: standard::MODULES,
        names: &names,
    };
    declare::load(&base, &texts)
}

/// The messages for these files, one on each line.
pub fn faults(files: &[&str]) -> String {
    match load(files) {
        Ok(_) => String::new(),
        Err(found) => {
            let lines: Vec<String> = found.iter().map(|fault| fault.to_string()).collect();
            lines.join("\n")
        }
    }
}

/// The module of the guide with a change.
pub fn changed(old: &str, new: &str) -> String {
    assert_eq!(SAMPLES.matches(old).count(), 1, "{old}");
    SAMPLES.replace(old, new)
}

pub struct Shop {
    pub app: App,
    pub clerk: i64,
    pub manager: i64,
    /// 12 for 1250 each.
    pub goods: i64,
    pub partner: i64,
    pub gift: i64,
}

pub fn shop(text: &str) -> Shop {
    let (registry, views) = load(&[text]).unwrap();
    let app = open_with(registry, views, None).unwrap();
    let clerk = user(&app, "clerk", &["samples.user"]).unwrap();
    let manager = user(&app, "manager", &["samples.manager"]).unwrap();
    let (goods, partner) = app.run(&Ctx::system(), stocked).unwrap();
    let gift = app
        .run(&Ctx::user(clerk), |tx: &mut Tx| {
            let line = vals! { "product_id" => goods, "quantity" => 2 };
            let lines = vec![mkernel::Cmd::Create(line)];
            tx.create(GIFT, vals! { "partner_id" => partner, "line_ids" => lines })
        })
        .unwrap();
    Shop {
        app,
        clerk,
        manager,
        goods,
        partner,
        gift,
    }
}

fn stocked(tx: &mut Tx) -> Res<(i64, i64)> {
    let partner = tx.create("res.partner", vals! { "name" => "견본 손님" })?;
    let goods = vals! { "name" => "견본품", "is_stocked" => true };
    let goods = tx.create("product.product", goods)?;
    let company = tx.xid("base.company")?;
    let plan = plan::Plan {
        kind: transfer::Kind::In,
        warehouse: warehouse::of_company(tx, company)?,
        partner: None,
        date: tx.today(),
        origin: "시험".to_string(),
        set: Vals::new(),
        wants: vec![plan::Want {
            product: goods,
            quantity: Dec::from_int(12)?,
            unit: tx.link("product.product", goods, "unit_id")?.unwrap(),
            set: vals! { "unit_cost" => 1250 },
        }],
    };
    let made = plan::create(tx, &plan)?.unwrap();
    complete::complete(tx, made, plan.date)?;
    Ok((goods, partner))
}

impl Shop {
    pub fn press(&self, who: i64, button: &str, args: &Vals) -> Res<Outcome> {
        let ids = [self.gift];
        self.app.run(&Ctx::user(who), |tx: &mut Tx| {
            tx.run_action(GIFT, button, &ids, args)
        })
    }

    /// What the dialog keeps until the user agrees.
    pub fn review(&self) -> Vals {
        match self.press(self.clerk, "send", &Vals::new()).unwrap() {
            Outcome::Dialog { args, .. } => args,
            other => panic!("{other:?}"),
        }
    }

    pub fn send(&self) -> Res<Outcome> {
        self.press(self.clerk, "send_confirm", &self.review())
    }

    pub fn see<T, F: FnOnce(&mut Tx) -> Res<T>>(&self, look: F) -> T {
        self.app.run(&Ctx::system(), look).unwrap()
    }

    /// How many are left and what they are worth, after a check of all books.
    pub fn stock(&self) -> (i64, i64) {
        let goods = self.goods;
        self.see(|tx: &mut Tx| {
            check::invariants(tx)?;
            let company = tx.xid("base.company")?;
            let stock = value::stock_of(tx, goods, company)?;
            let whole = |number: Dec| number.shown().replace(',', "").parse::<i64>().unwrap();
            Ok((whole(stock.quantity), whole(stock.value)))
        })
    }
}
