//! A copy of all that a start needs, from before a module is deleted.

use crate::store::{APPROVALS, FOLDER, take_away};
use mbase::{Error, Res};
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// Where the copies go.
pub const BACKUPS: &str = "backups";
const SNAPSHOT: &str = "snapshot";
const LOG: &str = "wal";
const NEXT_LOG: &str = "wal.next";
const BLOCK: usize = 1024 * 1024;

/// The copy counts once it has its name.
pub fn make(folder: &Path, name: &str) -> Res<PathBuf> {
    let all = folder.join(BACKUPS);
    fs::create_dir_all(all.as_path())?;
    let (to, draft) = (
        all.as_path().join(name),
        all.as_path().join(format!("{name}.new")),
    );
    if to.as_path().exists() {
        return Err(Error::Storage(format!(
            "{}: 이미 있습니다.",
            to.as_path().display()
        )));
    }
    fs::create_dir_all(draft.as_path().join(FOLDER))?;
    for file in [SNAPSHOT, LOG, NEXT_LOG, APPROVALS] {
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

/// Makes the ledger what it was in the copy, which stays. Nobody may have it open. The copy was made right after a new
/// snapshot, so that has everything. The logs go first: whenever the program is cut off, what is there can be opened.
pub fn put_back(folder: &Path, from: &Path) -> Res<()> {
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
