//! Brings a form that is on the screen up to date without building it anew, so nobody loses the place where they type.

use super::draft::Filled;
use super::editing;
use crate::a2ui::{At, token};
use crate::ask::Ask;
use crate::place::FormPlace;
use crate::reply::Reply;
use mbase::{Json, Res};
use mkernel::Tx;

/// Sends what is different from the data model that came with the request.
pub fn send(
    ask: &Ask,
    tx: &mut Tx,
    reply: &mut Reply,
    place: &FormPlace,
    filled: &mut Filled,
    notice: &str,
) -> Res<()> {
    let look = filled.kept.look.clone();
    let page = editing::page(ask, tx, place, filled, notice, true)?;
    for (path, value) in differences(ask.main, &page.surface.data) {
        let at = At::<Json>::new(&path);
        match value {
            Some(value) => reply.set(&at, &value),
            None => reply.clear(&at),
        }
    }
    if filled.kept.look != look {
        reply.components(page.surface.components);
    }
    Ok(())
}

/// The paths where the models differ, with the new value or `None` if there is none. Every input has a path of its own;
/// a table of lines goes as a whole.
fn differences(old: &Json, new: &Json) -> Vec<(String, Option<Json>)> {
    let mut found = Vec::new();
    let none = Vec::new();
    let groups = |json: &Json| json.as_obj().unwrap_or(&none).to_vec();
    for (name, new) in groups(new) {
        let path = format!("/{}", token(&name));
        match (old.get(&name), &new) {
            (Some(old), _) if *old == new => {}
            (Some(old @ Json::Obj(_)), Json::Obj(fields)) => {
                for (key, value) in fields {
                    if old.get(key) != Some(value) {
                        found.push((format!("{path}/{}", token(key)), Some(value.clone())));
                    }
                }
                for (key, _) in groups(old) {
                    if new.get(&key).is_none() {
                        found.push((format!("{path}/{}", token(&key)), None));
                    }
                }
            }
            _ => found.push((path, Some(new))),
        }
    }
    for (name, _) in groups(old) {
        if new.get(&name).is_none() {
            found.push((format!("/{}", token(&name)), None));
        }
    }
    found
}
