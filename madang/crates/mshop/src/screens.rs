//! What the screens are made of. Each is a file in the format of A2UI that a company may replace by its own, so all of it is
//! looked at before the first customer comes.

use mbase::{Error, Json, Res};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

pub const NAMES: [&str; 15] = [
    "login",
    "join",
    "goods",
    "basket",
    "orders",
    "order",
    "approvals",
    "approval",
    "quotes",
    "quote",
    "evidence",
    "shipments",
    "invoices",
    "account",
    "people",
];

/// What a part may send.
pub const EVENTS: [&str; 25] = [
    "auth.login",
    "auth.join",
    "auth.password",
    "auth.logout",
    "list.query",
    "form.change",
    "order.send",
    "order.ask",
    "order.quote",
    "order.again",
    "approval.accept",
    "approval.return",
    "approval.back",
    "quote.accept",
    "quote.ask",
    "quote.say",
    "quote.decline",
    "people.save",
    "people.invite",
    "people.rule",
    "shipment.receive",
    "evidence.sign",
    "key.add",
    "key.end",
    "nav.open",
];

pub struct Screens {
    parts: BTreeMap<&'static str, Json>,
    pub catalog: String,
}

fn said<'a>(json: &'a Json, name: &str) -> &'a str {
    json.get(name).and_then(Json::as_str).unwrap_or_default()
}

fn read(file: &str) -> Res<Json> {
    let text =
        fs::read_to_string(file).map_err(|error| Error::Invalid(format!("{file}: {error}")))?;
    Json::parse(&text).map_err(|error| Error::Invalid(format!("{file}: {error}")))
}

impl Screens {
    /// The screens in `web`, or the one of the company where its folder has it.
    pub fn load(web: &str, face: Option<&str>) -> Res<Screens> {
        let catalog = read(&format!("{web}/catalog.json"))?;
        let mut parts = BTreeMap::new();
        for name in NAMES {
            let own = face.map(|face| format!("{face}/screens/{name}.json"));
            let file = own
                .filter(|file| Path::new(file).exists())
                .unwrap_or_else(|| format!("{web}/screens/{name}.json"));
            let screen = read(&file)?;
            check(&screen, &catalog).map_err(|why| Error::Invalid(format!("{file}: {why}")))?;
            parts.insert(
                name,
                screen.get("components").cloned().unwrap_or(Json::Null),
            );
        }
        Ok(Screens {
            parts,
            catalog: said(&catalog, "catalogId").to_string(),
        })
    }

    pub fn parts(&self, name: &str) -> Json {
        self.parts.get(name).cloned().unwrap_or(Json::Null)
    }
}

/// Each part is one of the catalog, with nothing that it doesn't know, and is at one place below the root.
pub fn check(screen: &Json, catalog: &Json) -> Result<(), String> {
    let all = screen
        .arr("components")
        .map_err(|_| "components가 없습니다.".to_string())?;
    let mut ids = BTreeSet::new();
    for part in all {
        let id = said(part, "id");
        if id.is_empty() || !ids.insert(id) {
            return Err(format!("id '{id}'이(가) 없거나 두 번 있습니다."));
        }
        check_part(part, catalog).map_err(|why| format!("{id}: {why}"))?;
    }
    if !ids.contains("root") {
        return Err("root가 없습니다.".to_string());
    }
    let mut placed = BTreeSet::from(["root"]);
    for part in all {
        let children = part.get("children").and_then(Json::as_arr);
        for child in children.unwrap_or_default() {
            let child = child.as_str().unwrap_or_default();
            if !ids.contains(child) {
                return Err(format!("children의 '{child}'이(가) 없습니다."));
            }
            if !placed.insert(child) {
                return Err(format!("'{child}'의 자리가 둘입니다."));
            }
        }
    }
    match ids.difference(&placed).next() {
        Some(id) => Err(format!("'{id}'의 자리가 없습니다.")),
        None => Ok(()),
    }
}

fn check_part(part: &Json, catalog: &Json) -> Result<(), String> {
    let kind = said(part, "component");
    let known = catalog
        .get("components")
        .and_then(|it| it.get(kind))
        .and_then(|it| it.get("properties"))
        .ok_or_else(|| format!("모르는 부품 '{kind}'입니다."))?;
    for (name, value) in part.as_obj().unwrap_or_default() {
        if name != "id" && known.get(name).is_none() {
            return Err(format!("{kind}에는 '{name}'이(가) 없습니다."));
        }
        if let Some(event) = value.get("event") {
            let event = said(event, "name");
            if !EVENTS.contains(&event) {
                return Err(format!("{name}: 모르는 동작 '{event}'입니다."));
            }
        }
    }
    Ok(())
}
