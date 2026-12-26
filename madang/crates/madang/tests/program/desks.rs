//! Several people at their screens at once. Each of them presses what the page shows, types into its fields and answers
//! its dialogs, while the others change the same documents. Pages are therefore often out of date.

use crate::books;
use crate::chance::Chance;
use app_base::demo;
use mbase::{Error, Json, Res};
use mkernel::*;
use mprogram::standard;
use mui::testing::{Browser, open};
use mui::{App, declare};
use std::collections::BTreeMap;

/// The administrator once more, at the other channel.
const ADMINISTRATION: &str = "administration";

const PEOPLE: &[&str] = &[
    "director",
    "manager",
    "sales",
    "purchase",
    "stock",
    "account",
    "account",
    "admin",
    ADMINISTRATION,
];

/// Whose latest records they open.
const DOCUMENTS: &[&str] = &[
    "sale.order",
    "sale.order",
    "purchase.order",
    "purchase.order",
    "stock.transfer",
    "stock.transfer",
    "account.move",
    "account.move",
    "account.payment",
    "stock.count",
    "stock.quant",
    "product.product",
    "res.partner",
    "crm.lead",
];

const PLACES: &[&str] = &[
    "form/sale.order/new",
    "form/purchase.order/new",
    "form/account.move/new",
    "form/account.payment/new",
    "form/stock.transfer/new",
    "form/stock.count/new",
    "home",
];

const NUMBERS: &[&str] = &[
    "1", "2", "3", "0", "0.5", "10", "-1", "1000", "12500", "99999999", "0.01", "",
];

const OURS: &[&str] = &["내부 오류", "저장소에 문제", "금액이나 수량이 너무 큽니다"];

struct Person<'a> {
    login: &'static str,
    app: &'a App,
    browser: Browser<'a>,
    chance: Chance,
    told: BTreeMap<String, usize>,
}

impl<'a> Person<'a> {
    /// `app` is the channel where the person sits.
    fn new(app: &'a App, login: &'static str, seed: u64) -> Res<Person<'a>> {
        let account = if login == ADMINISTRATION {
            "admin"
        } else {
            login
        };
        let user = app.run(&Ctx::system(), |tx| demo::user(tx, account))?;
        Ok(Person {
            login,
            app,
            browser: Browser::of(app, user)?,
            chance: Chance::new(seed),
            told: BTreeMap::new(),
        })
    }

    fn count(&mut self, what: String) {
        let count = self.told.entry(what).or_default();
        *count = count.saturating_add(1);
    }

    /// Does something. Says what it was.
    fn step(&mut self) -> Res<String> {
        let has_dialog = self.browser.has("dialog");
        let what = match (has_dialog, self.chance.below(10)) {
            (true, 0..=3) | (false, 0..=2) => self.fill(has_dialog)?,
            (true, _) | (false, 3..=7) => self.press(has_dialog)?,
            _ => self.wander()?,
        };
        let mut words = self.browser.notice();
        for surface in ["main", "dialog"] {
            words.push_str(self.browser.data(surface, "/notice").as_str().unwrap_or(""));
            for component in self.browser.components(surface) {
                words.push_str(component.str("text").unwrap_or(""));
            }
        }
        let place = self.browser.location();
        let what = format!(
            "{} on {place}: {what} -> {}",
            self.login,
            self.browser.notice()
        );
        if self.browser.status != 200 || OURS.iter().any(|ours| words.contains(ours)) {
            return Err(Error::Bug(format!("{what} {words}")));
        }
        Ok(what)
    }

    fn wander(&mut self) -> Res<String> {
        let place = if self.chance.once_in(4) {
            self.chance.pick(PLACES).unwrap_or("home").to_string()
        } else {
            let model = self.chance.pick(DOCUMENTS).unwrap_or("sale.order");
            let ids = self.app.run(&Ctx::system(), |tx| {
                let last = Query::new(Domain::All).order("id desc").page(0, 6);
                tx.page(model, &last)
            })?;
            match self.chance.pick(&ids) {
                Some(id) => format!("form/{model}/{id}"),
                None => "home".to_string(),
            }
        };
        self.browser.visit(&place)?;
        Ok(format!("goes to {place}"))
    }

    fn press(&mut self, has_dialog: bool) -> Res<String> {
        let surface = if has_dialog { "dialog" } else { "main" };
        let mut buttons = Vec::new();
        for component in self.browser.components(surface) {
            let name = component.path("/action/event/name");
            let name = name.and_then(|name| name.as_str()).unwrap_or("");
            if !name.is_empty() && !name.starts_with("auth") && name != "form.discard" {
                buttons.push(component.str("id")?.to_string());
            }
        }
        let is_dull = |id: &str| matches!(id, "run_copy" | "run_delete" | "run_cancel" | "cancel");
        let mut button = self.chance.one_of(&buttons);
        if button.is_some_and(|id| is_dull(id)) {
            button = self.chance.one_of(&buttons);
        }
        let save = buttons.iter().find(|id| id.as_str() == "save");
        if save.is_some() && !self.chance.once_in(3) {
            button = save;
        }
        let Some(button) = button else {
            return self.wander();
        };
        self.browser.press(surface, button, "action", &[])?;
        self.count(button.clone());
        Ok(format!("presses {button} in {surface}"))
    }

    fn fill(&mut self, has_dialog: bool) -> Res<String> {
        let surface = if has_dialog { "dialog" } else { "main" };
        let mut inputs = Vec::new();
        for component in self.browser.components(surface) {
            let kind = component.str("component")?;
            if matches!(kind, "InputField" | "RecordPicker" | "LineItems") {
                inputs.push(component.clone());
            }
        }
        if !self.chance.once_in(3) && inputs.iter().any(is_lines) {
            inputs.retain(is_lines);
        }
        let Some(input) = self.chance.one_of(&inputs) else {
            return self.press(has_dialog);
        };
        let id = input.str("id")?;
        let mut path = String::new();
        if is_lines(input) {
            if input.get("onChange").is_some() {
                path = self.fill_line(surface, input)?;
            }
        } else if let Some(bound) = input.path("/value/@path").and_then(|path| path.as_str()) {
            path = bound.to_string();
            let kind = input.str("kind").unwrap_or("record");
            self.write(surface, &path, kind, input.str("source").unwrap_or(""), "")?;
        }
        if !path.is_empty() && input.get("onChange").is_some() {
            self.browser.press(surface, id, "onChange", &[])?;
        }
        self.count(format!("fills {id}"));
        Ok(format!("fills {path} in {surface}"))
    }

    /// Changes a cell, or adds or takes away a line. Gives the path of the lines, nothing if there was nothing to do.
    fn fill_line(&mut self, surface: &str, input: &Json) -> Res<String> {
        let path = input.path("/lines/@path").and_then(|path| path.as_str());
        let path = path.unwrap_or("").to_string();
        let may = |what: &str| input.bool(what).unwrap_or(false);
        let mut lines = self.browser.data(surface, &path);
        let mut lines = match &mut lines {
            Json::Arr(lines) => std::mem::take(lines),
            _ => Vec::new(),
        };
        if may("canAdd") && (lines.is_empty() || self.chance.once_in(4)) {
            lines.push(Json::obj(vec![
                ("id", Json::from("")),
                ("kind", Json::from("item")),
                ("cells", input.get("newLine").cloned().unwrap_or(Json::Null)),
            ]));
        } else if may("canRemove") && !lines.is_empty() && self.chance.once_in(8) {
            lines.remove(self.chance.below(lines.len()));
            self.browser.put(surface, &path, Json::Arr(lines));
            return Ok(path);
        }
        self.browser.put(surface, &path, Json::Arr(lines.clone()));
        let mut columns = Vec::new();
        for column in input.arr("columns")? {
            if !column.bool("readonly").unwrap_or(false) {
                columns.push(column);
            }
        }
        let place = self.chance.below(lines.len());
        let (Some(line), Some(column)) = (lines.get(place), self.chance.one_of(&columns)) else {
            return Ok(String::new());
        };
        let cell = format!("{path}/{place}/cells/{}", column.str("field")?);
        let row = line.str("id").unwrap_or("");
        let source = column.str("source").unwrap_or("");
        self.write(surface, &cell, column.str("kind")?, source, row)?;
        Ok(path)
    }

    fn write(&mut self, surface: &str, path: &str, kind: &str, source: &str, row: &str) -> Res<()> {
        let value = match kind {
            "number" | "money" => Json::from(self.chance.pick(NUMBERS).unwrap_or("1")),
            "date" => {
                let back = i32::try_from(self.chance.below(70)).unwrap_or(0);
                let days = 10i32.saturating_sub(back);
                let day = self
                    .app
                    .run(&Ctx::system(), |tx| tx.today().add_days(days))?;
                Json::from(day.to_string())
            }
            "record" | "records" => {
                let args = Json::obj(vec![
                    ("source", Json::from(source)),
                    ("row", Json::from(row)),
                    ("query", Json::from("")),
                    ("limit", Json::from(20i64)),
                ]);
                let hits = match self.browser.call("recordSearch", args) {
                    Ok(hits) => hits.as_arr().unwrap_or(&[]).to_vec(),
                    Err(Error::Invalid(_)) => return Ok(()),
                    Err(error) => return Err(error),
                };
                let Some(hit) = self.chance.one_of(&hits).cloned() else {
                    return Ok(());
                };
                if self.browser.data(surface, path).as_arr().is_some() {
                    Json::Arr(vec![hit])
                } else {
                    hit
                }
            }
            _ => Json::from("메모"),
        };
        self.browser.put(surface, path, value);
        Ok(())
    }
}

fn is_lines(input: &Json) -> bool {
    input.str("component").is_ok_and(|kind| kind == "LineItems")
}

fn day(seed: u64, steps: usize) -> Res<()> {
    let app = open(standard::MODULES)?;
    let (_, views) = declare(standard::MODULES)?;
    app.run(&Ctx::system(), standard::load_demo)?;
    let admin = app.admin();
    let mut people = Vec::new();
    for login in PEOPLE {
        let channel = if *login == ADMINISTRATION {
            &admin
        } else {
            &app
        };
        let own = seed.saturating_mul(100);
        let place = u64::try_from(people.len()).unwrap_or(0);
        people.push(Person::new(channel, login, own.saturating_add(place))?);
    }
    let mut chance = Chance::new(seed);
    let mut last = Vec::new();
    for number in 0..steps {
        let who = chance.below(people.len());
        let Some(person) = people.get_mut(who) else {
            continue;
        };
        let done = person.step();
        let checked = done.and_then(|what| {
            last.push(what);
            app.run(&Ctx::system(), |tx| {
                books::hold(tx, true)?;
                if number % 50 == 49 {
                    let today = tx.today();
                    books::reports_agree(tx, &views.office, today)?;
                }
                Ok(())
            })
        });
        let old = last.len().saturating_sub(12);
        last.drain(..old);
        checked.map_err(|error| {
            Error::Bug(format!(
                "seed {seed}, step {number}: {error:?} after {last:#?}"
            ))
        })?;
    }
    for person in people {
        println!("{}: {:?}", person.login, person.told);
    }
    Ok(())
}

#[test]
fn a_day_of_eight_people() -> Res<()> {
    let told = |name: &str| std::env::var(name).ok()?.parse::<u64>().ok();
    let steps = told("STEPS").and_then(|steps| usize::try_from(steps).ok());
    day(told("SEASON").unwrap_or(1), steps.unwrap_or(400))
}
