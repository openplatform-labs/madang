//! Carries out what the administrator has asked for, while nobody works with the data.

use super::acts::{must_be_empty, package};
use super::left::sweep;
use super::tell::fail;
use super::*;
use crate::store::{self, APPROVALS, Change, FOLDER, Undo};
use mbase::platform::log;
use mbase::{Error, Res, Zone};
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// Where a copy of all files goes before a module is deleted.
pub const BACKUPS: &str = "backups";
const FILES: [&str; 4] = ["snapshot", "wal", "wal.next", APPROVALS];
const BLOCK: usize = 1024 * 1024;

struct Wish {
    id: i64,
    name: String,
    what: String,
    text: String,
}

/// Changes the files as the wishes say. The program has to start again if this gives something, and to `restore` it if that
/// fails. A wish that can't be granted is taken off, and the record says why.
pub fn settle(app: &App, folder: &Path) -> Res<Option<Undo>> {
    let mut wishes = app.run(&Ctx::system(), wishes)?;
    let mut granted = Vec::new();
    while let Some(wish) = wishes.pop() {
        // Somebody may have made a document since.
        let result = app.run(&Ctx::system(), |tx| match wish.what.as_str() {
            REMOVE => must_be_empty(tx, &package(&wish.text)?),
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

fn wishes(tx: &mut Tx) -> Res<Vec<Wish>> {
    let mut found = Vec::new();
    for id in tx.search(MODEL, field("wish").is_set())? {
        found.push(Wish {
            id,
            name: tx.text(MODEL, id, "name")?,
            what: tx.text(MODEL, id, "wish")?,
            text: tx.text(MODEL, id, "text")?,
        });
    }
    Ok(found)
}

fn grant(app: &App, folder: &Path, wishes: &[Wish]) -> Res<Undo> {
    let gone: Vec<&Wish> = wishes.iter().filter(|it| it.what == REMOVE).collect();
    if !gone.is_empty() {
        app.checkpoint()?;
        let to = back_up(app, folder)?;
        log(
            "info",
            &format!("copied all data to {}", to.as_path().display()),
        );
        app.run(&Ctx::system(), |tx| {
            for wish in &gone {
                sweep(tx, &package(&wish.text)?)?;
            }
            Ok(())
        })?;
    }
    let mut changes = Vec::new();
    for wish in wishes {
        let change = match wish.what.as_str() {
            INSTALL => Change::Install(wish.text.clone()),
            STOP => Change::Stop,
            START => Change::Start,
            REMOVE => Change::Remove,
            _ => continue,
        };
        log("info", &format!("module {}: {}", wish.name, wish.what));
        changes.push((wish.name.clone(), change));
    }
    store::change(folder, &changes)
}

/// All that a start needs. The copy counts once it has its name.
fn back_up(app: &App, folder: &Path) -> Res<PathBuf> {
    let now = app.run(&Ctx::system(), |tx| Ok(tx.now()))?;
    let name: String = now
        .iso_in(Zone::from_minutes(0)?)
        .chars()
        .filter(|letter| letter.is_ascii_digit())
        .take(14)
        .collect();
    let all = folder.join(BACKUPS);
    fs::create_dir_all(all.as_path())?;
    let (to, draft) = (
        all.as_path().join(name.as_str()),
        all.as_path().join(format!("{name}.new")),
    );
    if to.as_path().exists() {
        return Err(Error::Storage(format!(
            "{}: 이미 있습니다.",
            to.as_path().display()
        )));
    }
    fs::create_dir_all(draft.as_path().join(FOLDER))?;
    for file in FILES {
        copy(
            folder.join(file).as_path(),
            draft.as_path().join(file).as_path(),
        )?;
    }
    let from = folder.join(FOLDER);
    if from.as_path().is_dir() {
        for entry in fs::read_dir(from.as_path())? {
            let entry = entry?;
            if entry.metadata()?.is_file() {
                copy(
                    entry.path().as_path(),
                    draft
                        .as_path()
                        .join(FOLDER)
                        .as_path()
                        .join(entry.file_name())
                        .as_path(),
                )?;
            }
        }
    }
    File::open(draft.as_path().join(FOLDER))?.sync_all()?;
    File::open(draft.as_path())?.sync_all()?;
    fs::rename(draft.as_path(), to.as_path())?;
    File::open(all.as_path())?.sync_all()?;
    Ok(to)
}

/// Only the user who runs the program can read the copy. A file that isn't there is left out.
fn copy(from: &Path, to: &Path) -> Res<()> {
    let mut from = match File::open(from) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(Error::from(error)),
    };
    let mut copy = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(to)?;
    let mut block = vec![0u8; BLOCK];
    loop {
        let size = from.read(&mut block)?;
        let Some(part) = block.get(..size).filter(|part| !part.is_empty()) else {
            break;
        };
        copy.write_all(part)?;
    }
    Ok(copy.sync_all()?)
}
