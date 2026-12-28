//! Brings the records in line with the files after a start.

use super::acts::{package, put_away, told};
use super::*;
use crate::store::{IN_USE, STOPPED, Seen};
use mbase::{Error, Res};
use std::collections::BTreeSet;

/// A module that is part of the program.
#[derive(Debug, Clone, Copy)]
pub struct Builtin {
    pub name: &'static str,
    pub label: &'static str,
    pub summary: &'static str,
}

/// `failed` is why the last start didn't succeed, so that the files are as they were before.
pub fn tell(tx: &mut Tx, own: &[Builtin], files: &[Seen], failed: Option<&str>) -> Res<()> {
    tx.set_setting(RESTART, "")?;
    for one in own {
        let vals = vals! {
            "name" => one.name,
            "label" => one.label,
            "maker" => "마당",
            "summary" => one.summary,
            "state" => BUILTIN,
        };
        save(tx, one.name, vals)?;
    }
    let mut there: BTreeSet<&str> = own.iter().map(|one| one.name).collect();
    for file in files {
        there.insert(file.name.as_str());
        match file.state {
            "" => found(tx, file)?,
            state => in_place(tx, file, state)?,
        }
    }
    let states = keys(&[IN_USE, STOPPED, BUILTIN]);
    for id in tx.search(MODEL, field("state").is_in(states))? {
        let name = tx.text(MODEL, id, "name")?;
        if !there.contains(name.as_str()) {
            put_away(tx, id, "지웠습니다.")?;
        }
    }
    // Somebody has stopped halfway.
    let halfway = shop::every(field("state").eq(GATHERED));
    let halfway = tx.search(MODEL, halfway)?;
    if !halfway.is_empty() {
        tx.delete(MODEL, &halfway)?;
    }
    update::close(tx)?;
    if let Some(why) = failed {
        for id in tx.search(MODEL, field("wish").is_set())? {
            fail(tx, id, &Error::Invalid(why.to_string()))?;
        }
    }
    shop::greet(tx)?;
    shop::refresh(tx)
}

/// Takes a wish off that couldn't be granted.
pub(super) fn fail(tx: &mut Tx, id: i64, error: &Error) -> Res<()> {
    let why = error.user_message();
    let wish = tx.text(MODEL, id, "wish")?;
    let mut vals = vals! { "wish" => Value::Null, "trouble" => why.as_str() };
    if wish == INSTALL || wish == EXCHANGE {
        vals.put("allowed_by", Value::Null);
        vals.put("allowed_at", Value::Null);
    }
    if wish == EXCHANGE {
        // It needs another try before anybody can allow it again.
        vals.put("test", Value::Null);
    }
    tx.write(MODEL, &[id], vals)?;
    let mut labels = WISHES.iter();
    let label = labels.find(|(key, _)| *key == wish).map_or("", |it| it.1);
    tx.post(MODEL, id, &format!("{label}: 하지 못했습니다.\n{why}"))?;
    Ok(())
}

fn known(tx: &mut Tx, name: &str) -> Res<Option<i64>> {
    update::current(tx, name)
}

fn save(tx: &mut Tx, name: &str, vals: Vals) -> Res<i64> {
    match known(tx, name)? {
        Some(id) => {
            tx.write(MODEL, &[id], vals)?;
            Ok(id)
        }
        None => tx.create(MODEL, vals),
    }
}

/// The file isn't the one that came from there.
fn forget_store(vals: &mut Vals) {
    for name in ["store", "batch", "others"] {
        vals.put(name, "");
    }
}

/// A file that somebody has put there or changed, and nobody has allowed.
fn found(tx: &mut Tx, file: &Seen) -> Res<()> {
    let known = known(tx, &file.name)?;
    if let Some(id) = known
        && tx.text(MODEL, id, "state")? == WAITING
    {
        return Ok(());
    }
    let mut vals = match package(&file.text) {
        Ok(package) => told(&package, &file.text),
        // It can only be put away.
        Err(_) => vals! { "text" => file.text.as_str(), "sha256" => file.sha256.as_str() },
    };
    vals.put("name", file.name.as_str());
    if !vals.has("label") {
        vals.put("label", file.name.as_str());
    }
    forget_store(&mut vals);
    vals.put("state", WAITING);
    vals.put("trouble", file.faults.as_str());
    let id = match known {
        Some(id) => {
            vals.put("wish", Value::Null);
            vals.put("allowed_by", Value::Null);
            vals.put("allowed_at", Value::Null);
            tx.write(MODEL, &[id], vals)?;
            id
        }
        None => tx.create(MODEL, vals)?,
    };
    let sum = &file.sha256;
    tx.post(
        MODEL,
        id,
        &format!("자료 폴더에서 찾았습니다. SHA-256: {sum}"),
    )?;
    Ok(())
}

/// A file that the program runs with.
fn in_place(tx: &mut Tx, file: &Seen, state: &str) -> Res<()> {
    let before = match known(tx, &file.name)? {
        Some(id) => (
            tx.text(MODEL, id, "state")?,
            tx.text(MODEL, id, "wish")?,
            tx.text(MODEL, id, "sha256")?,
        ),
        None => (String::new(), String::new(), String::new()),
    };
    let mut vals = told(&package(&file.text)?, &file.text);
    vals.put("state", state);
    let is_granted = match before.1.as_str() {
        INSTALL => file.sha256 == before.2,
        STOP => state == STOPPED,
        START => state == IN_USE,
        _ => false,
    };
    if is_granted {
        vals.put("wish", Value::Null);
        vals.put("trouble", "");
        // From here on each of them goes its own way.
        vals.put("batch", "");
        vals.put("others", "");
    }
    if file.sha256 != before.2 {
        forget_store(&mut vals);
    }
    let id = save(tx, &file.name, vals)?;
    let is_new = field("state")
        .eq(UPDATE)
        .and(field("name").eq(file.name.as_str()));
    let is_new = is_new.and(field("sha256").eq(file.sha256.as_str()));
    if tx.count(MODEL, is_new)? > 0 {
        // `update` tells of it.
        return Ok(());
    }
    let words = match (before.0.as_str(), state) {
        (old, new) if old == new && before.2 == file.sha256 => return Ok(()),
        (STOPPED, IN_USE) => "다시 켰습니다.",
        (_, STOPPED) => "중지했습니다.",
        _ if is_granted => "설치했습니다.",
        _ => "서버를 켜는 명령으로 허락한 파일을 설치했습니다.",
    };
    tx.post(MODEL, id, words)?;
    Ok(())
}
