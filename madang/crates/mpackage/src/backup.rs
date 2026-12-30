//! A copy of all that a start needs, from before a module is deleted or replaced.

use crate::bundle::ENDING;
use crate::store::{APPROVALS, FOLDER, SINGLE, replace, take_away};
use mbase::{Error, Res};
use mkernel::Home;
use mui::App;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// Where the copies go.
pub const BACKUPS: &str = "backups";
const SNAPSHOT: &str = "snapshot";
const LOG: &str = "wal";
const NEXT_LOG: &str = "wal.next";
/// Has the name of the copy as long as files and ledger are being changed together.
const CHANGING: &str = "modules.changing";
const BLOCK: usize = 1024 * 1024;

/// The copy counts once it has its name, which begins with `name`. The records come from the memory, so it is the same
/// wherever they are kept.
pub fn make(app: &App, folder: &Path, name: &str) -> Res<PathBuf> {
    let all = folder.join(BACKUPS);
    fs::create_dir_all(all.as_path())?;
    let mut to = all.as_path().join(name);
    let mut number = 1_usize;
    while to.as_path().exists() {
        number = number.saturating_add(1);
        to = all.as_path().join(format!("{name}-{number}"));
    }
    let draft = all.as_path().join(format!("{name}.new"));
    if let Err(error) = fill(app, folder, all.as_path(), draft.as_path(), to.as_path()) {
        // Most likely the disk is full, and then a half copy would only make it worse.
        let _ = fs::remove_dir_all(draft.as_path());
        return Err(error);
    }
    Ok(to)
}

fn fill(app: &App, folder: &Path, all: &Path, draft: &Path, to: &Path) -> Res<()> {
    fs::create_dir_all(draft.join(FOLDER))?;
    app.twin(draft)?.write()?;
    copy(
        folder.join(APPROVALS).as_path(),
        draft.join(APPROVALS).as_path(),
    )?;
    let from = folder.join(FOLDER);
    if from.as_path().is_dir() {
        for entry in fs::read_dir(from.as_path())? {
            let entry = entry?;
            if entry.metadata()?.is_file() {
                copy(
                    entry.path().as_path(),
                    draft
                        .join(FOLDER)
                        .as_path()
                        .join(entry.file_name())
                        .as_path(),
                )?;
            }
        }
    }
    File::open(draft.join(FOLDER))?.sync_all()?;
    File::open(draft)?.sync_all()?;
    fs::rename(draft, to)?;
    Ok(File::open(all)?.sync_all()?)
}

/// Makes the ledger what it was in the copy, which stays. Nobody may have it open. With files the logs go first: whenever the program is cut off, what is there can be opened.
pub fn put_back(home: &Home, from: &Path) -> Res<()> {
    if home.is_in_postgres() {
        return home.put_back(from.join(SNAPSHOT).as_path());
    }
    let folder = home.folder();
    let draft = folder.join("snapshot.old");
    take_away(draft.as_path())?;
    copy(from.join(SNAPSHOT).as_path(), draft.as_path())?;
    if !draft.as_path().exists() {
        return Err(Error::Storage(format!(
            "{}: 장부의 복사본이 없습니다.",
            from.display()
        )));
    }
    take_away(folder.join(NEXT_LOG).as_path())?;
    take_away(folder.join(LOG).as_path())?;
    fs::rename(draft.as_path(), folder.join(SNAPSHOT))?;
    Ok(File::open(folder)?.sync_all()?)
}

/// Says that from here on what is there may be half of the old and half of the new.
pub fn mark(folder: &Path, copy: &Path) -> Res<()> {
    let name = copy.file_name().and_then(|name| name.to_str());
    replace(folder, CHANGING, name.unwrap_or_default())
}

/// The change is complete, or taken back. Call it before anybody works with the data.
pub fn forget(folder: &Path) -> Res<()> {
    take_away(folder.join(CHANGING).as_path())
}

/// If the last program was cut off in the middle of a change, all becomes what it was before. Call it before anything is
/// read. The program may be cut off here too, and do the same again.
pub fn recover(home: &Home) -> Res<bool> {
    let folder = home.folder();
    let mark = folder.join(CHANGING);
    if !mark.as_path().exists() {
        return Ok(false);
    }
    // Another program that runs here may be in the middle of it.
    let lock = File::open(folder.join("lock"))?;
    lock.try_lock().map_err(|_| {
        Error::Storage(format!(
            "{}: 다른 프로세스가 쓰고 있습니다.",
            folder.display()
        ))
    })?;
    let name = fs::read_to_string(mark.as_path())?;
    let from = folder.join(BACKUPS).as_path().join(name.trim_end());
    let from = from.as_path();
    if name.is_empty() || !from.join(SNAPSHOT).as_path().exists() {
        return Err(Error::Storage(format!(
            "{}: 모듈을 바꾸다 멈췄는데 백업이 없습니다. 백업을 제자리에 두고 다시 켜십시오.",
            from.display()
        )));
    }
    let (now, before) = (names(folder)?, names(from)?);
    let files = folder.join(FOLDER);
    fs::create_dir_all(files.as_path())?;
    for name in &before {
        let text = fs::read_to_string(from.join(FOLDER).as_path().join(name))?;
        replace(files.as_path(), name, &text)?;
    }
    for name in now.iter().filter(|name| !before.contains(name)) {
        take_away(files.as_path().join(name).as_path())?;
    }
    match fs::read_to_string(from.join(APPROVALS)) {
        Ok(text) => replace(folder, APPROVALS, &text)?,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            take_away(folder.join(APPROVALS).as_path())?;
        }
        Err(error) => return Err(Error::from(error)),
    }
    put_back(home, from)?;
    forget(folder)?;
    Ok(true)
}

/// The files of modules in an installation or a copy of one.
fn names(folder: &Path) -> Res<Vec<String>> {
    let mut found = Vec::new();
    let entries = match fs::read_dir(folder.join(FOLDER)) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(found),
        Err(error) => return Err(Error::from(error)),
    };
    for entry in entries {
        let Ok(name) = entry?.file_name().into_string() else {
            continue;
        };
        let ending = name.rsplit_once('.').map(|(_, ending)| ending);
        if ending == Some(SINGLE) || ending == Some(ENDING) {
            found.push(name);
        }
    }
    Ok(found)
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
