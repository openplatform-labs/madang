//! Carries out what the administrator has asked for, while nobody works with the data.

use super::acts::{must_be_empty, package};
use super::left::sweep;
use super::tell::fail;
use super::update::plan;
use super::*;
use crate::backup;
use crate::store::{self, Change, Undo};
use mbase::platform::log;
use mbase::{Error, Res, Zone};
use std::path::Path;

struct Wish {
    id: i64,
    name: String,
    what: String,
    text: String,
    store: String,
}

/// Changes the files as the wishes say. The program has to start again if this gives something, and to `restore` it if that
/// fails or if it `has_failed` already. A wish that can't be granted is taken off, and the record says why.
pub fn settle(app: &App, folder: &Path) -> Res<Option<Undo>> {
    let mut wishes = app.run(&Ctx::system(), wishes)?;
    let mut granted = Vec::new();
    // The new versions come last: what they were tried with has to be what the others leave.
    wishes.sort_by_key(|wish| wish.what != EXCHANGE);
    while let Some(wish) = wishes.pop() {
        // Somebody may have made a document since.
        let result = app.run(&Ctx::system(), |tx| match wish.what.as_str() {
            REMOVE => must_be_empty(tx, &package(&wish.text)?),
            EXCHANGE => must_be_as_seen(tx, wish.id),
            _ => Ok(()),
        });
        match result {
            Ok(()) => granted.push(wish),
            Err(error) => app.run(&Ctx::system(), |tx| fail(tx, wish.id, &error))?,
        }
    }
    if granted.is_empty() {
        return Ok(None);
    }
    match grant(app, folder, &granted) {
        Ok(undo) => Ok(Some(undo)),
        Err(error) => {
            log("error", &format!("modules: {error}"));
            app.run(&Ctx::system(), |tx| {
                for wish in &granted {
                    fail(tx, wish.id, &error)?;
                }
                Ok(())
            })?;
            Ok(None)
        }
    }
}

fn must_be_as_seen(tx: &mut Tx, id: i64) -> Res<()> {
    if tx.text(MODEL, id, "seen")? == plan(tx, false)? {
        return Ok(());
    }
    Err(Error::Invalid(
        "허락한 뒤에 모듈의 구성이 바뀌었습니다. 다시 확인하고 허락하십시오.".to_string(),
    ))
}

fn wishes(tx: &mut Tx) -> Res<Vec<Wish>> {
    let mut found = Vec::new();
    for id in tx.search(MODEL, field("wish").is_set())? {
        found.push(Wish {
            id,
            name: tx.text(MODEL, id, "name")?,
            what: tx.text(MODEL, id, "wish")?,
            text: tx.text(MODEL, id, "text")?,
            store: tx.text(MODEL, id, "store")?,
        });
    }
    Ok(found)
}

fn grant(app: &App, folder: &Path, wishes: &[Wish]) -> Res<Undo> {
    let gone: Vec<&Wish> = wishes.iter().filter(|it| it.what == REMOVE).collect();
    let mut changes = Vec::new();
    for wish in wishes {
        let change = match wish.what.as_str() {
            INSTALL => Change::Install {
                text: wish.text.clone(),
                store: wish.store.clone(),
            },
            STOP => Change::Stop,
            START => Change::Start,
            REMOVE => Change::Remove,
            EXCHANGE => Change::Update(wish.text.clone()),
            _ => continue,
        };
        log("info", &format!("module {}: {}", wish.name, wish.what));
        changes.push((wish.name.clone(), change));
    }
    let is_simple = |wish: &Wish| [INSTALL, STOP, START].contains(&wish.what.as_str());
    if wishes.iter().all(is_simple) {
        return store::change(folder, &changes);
    }
    app.checkpoint()?;
    let copy = backup::make(folder, &moment(app)?)?;
    log(
        "info",
        &format!("copied all data to {}", copy.as_path().display()),
    );
    backup::mark(folder, copy.as_path())?;
    app.run(&Ctx::system(), |tx| {
        for wish in &gone {
            sweep(tx, &package(&wish.text)?)?;
        }
        Ok(())
    })?;
    // From here on the ledger has lost what belonged to the modules, so it goes back together with the files.
    Ok(match store::change(folder, &changes) {
        Ok(undo) => undo.with_ledger(copy),
        Err(error) => {
            log("error", &format!("modules: {error}"));
            Undo::of_ledger(copy, error.user_message())
        }
    })
}

/// The name of a copy.
fn moment(app: &App) -> Res<String> {
    let now = app.run(&Ctx::system(), |tx| Ok(tx.now()))?;
    let now = now.iso_in(Zone::from_minutes(0)?);
    let digits = now.chars().filter(|letter| letter.is_ascii_digit());
    Ok(digits.take(14).collect())
}
