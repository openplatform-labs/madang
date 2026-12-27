//! What a module says about itself, in A2UI. It is shown by the program, so nothing in it may do or fetch anything.

use crate::fault::{Fault, Got, fault};
use mbase::Json;

const CATALOG: &str = "urn:madang:catalog:1";
const MOST_PARTS: usize = 100;
const MOST_LETTERS: usize = 20_000;
/// The components, each with the properties that it may have besides `id` and `component`.
const PARTS: [(&str, &[&str]); 12] = [
    ("Text", &["text", "variant"]),
    ("Icon", &["name"]),
    ("Row", &["children", "justify", "align"]),
    ("Column", &["children", "justify", "align"]),
    ("List", &["children", "direction", "align"]),
    ("Card", &["child"]),
    ("Tabs", &["tabs"]),
    ("Divider", &["axis"]),
    ("Section", &["title", "note", "columns", "children"]),
    ("Field", &["label", "value", "kind", "tags", "help", "wide"]),
    ("Badge", &["text", "tone"]),
    ("Notice", &["text", "tone", "title"]),
];

/// `line` is that of the word `about`, which stands before the text.
pub fn check(text: &str, line: usize) -> Got<()> {
    let bad = |text: &str| fault(line, text);
    let message = Json::parse(text).map_err(|error| bad(&error.user_message()))?;
    let surface = message.get("createSurface");
    let surface = surface.ok_or_else(|| bad("createSurface 메시지여야 합니다."))?;
    let said = |place: &Json, key: &str| {
        place
            .get(key)
            .and_then(|it| it.as_str().map(|text| text.to_string()))
    };
    if said(&message, "version").as_deref() != Some("1.0")
        || said(surface, "surfaceId").as_deref() != Some("about")
        || said(surface, "catalogId").as_deref() != Some(CATALOG)
    {
        return Err(bad(
            "version은 1.0, surfaceId는 about, catalogId는 urn:madang:catalog:1이어야 합니다.",
        ));
    }
    known(&message, &["version", "createSurface"], line)?;
    known(
        surface,
        &["surfaceId", "catalogId", "components", "dataModel"],
        line,
    )?;
    let parts = surface.get("components").and_then(|it| it.as_arr());
    let parts = parts.ok_or_else(|| bad("components가 없습니다."))?;
    if parts.len() > MOST_PARTS {
        return Err(bad("부품은 100개까지입니다."));
    }
    let mut ids = Vec::new();
    for part in parts {
        let id = said(part, "id").ok_or_else(|| bad("id가 없는 부품이 있습니다."))?;
        if ids.contains(&id) {
            return Err(bad(&format!("{id}: 같은 id가 둘입니다.")));
        }
        let name = said(part, "component").unwrap_or_default();
        let (_, allowed) = PARTS
            .iter()
            .find(|(known, _)| *known == name)
            .ok_or_else(|| bad(&format!("{id}: {name}은(는) 소개에 쓸 수 없는 부품입니다.")))?;
        let mut keys = vec!["id", "component"];
        keys.extend(allowed.iter());
        known(part, &keys, line)?;
        ids.push(id);
    }
    if !ids.iter().any(|id| id == "root") {
        return Err(bad("root라는 부품이 없습니다."));
    }
    // It is drawn from the root down. That has an end if nothing has two parents and the root has none.
    let mut used = vec!["root".to_string()];
    for part in parts {
        for child in children(part) {
            if !ids.contains(&child) || used.contains(&child) {
                let text = format!("{child}: 없는 부품이거나 두 곳에 놓았습니다.");
                return Err(bad(&text));
            }
            used.push(child);
        }
    }
    let mut letters = 0;
    count(surface, &mut letters, line)?;
    if letters > MOST_LETTERS {
        return Err(bad("글은 모두 합해 20,000자까지입니다."));
    }
    Ok(())
}

fn known(place: &Json, keys: &[&str], line: usize) -> Got<()> {
    let fields = place.as_obj().unwrap_or(&[]);
    match fields.iter().find(|(key, _)| !keys.contains(&key.as_str())) {
        Some((key, _)) => Err(fault(line, &format!("{key}: 소개에 쓸 수 없습니다."))),
        None => Ok(()),
    }
}

fn children(part: &Json) -> Vec<String> {
    let mut found: Vec<&Json> = Vec::new();
    found.extend(part.get("child"));
    found.extend(
        part.get("children")
            .and_then(|it| it.as_arr())
            .unwrap_or(&[]),
    );
    for tab in part.get("tabs").and_then(|it| it.as_arr()).unwrap_or(&[]) {
        found.extend(tab.get("child"));
    }
    let names = found
        .iter()
        .map(|it| it.as_str().unwrap_or_default().to_string());
    names.collect()
}

/// Counts the letters, and refuses every object that would be more than a value, such as a call or an event.
fn count(value: &Json, letters: &mut usize, line: usize) -> Result<(), Fault> {
    if let Some(text) = value.as_str() {
        *letters = letters.saturating_add(text.chars().count());
    }
    for item in value.as_arr().unwrap_or(&[]) {
        count(item, letters, line)?;
    }
    for (key, inner) in value.as_obj().unwrap_or(&[]) {
        if [
            "event",
            "action",
            "call",
            "functionCall",
            "svgPath",
            "url",
            "href",
        ]
        .contains(&key.as_str())
            || (key.starts_with('@') && key != "@path")
        {
            return Err(fault(line, &format!("{key}: 소개에 쓸 수 없습니다.")));
        }
        count(inner, letters, line)?;
    }
    Ok(())
}
