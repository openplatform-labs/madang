//! The files of a database: `snapshot` has all records at one moment, `wal` every transaction since, and `wal.next` those
//! from the moment on at which the last new snapshot was begun, if that isn't complete. `lock` keeps a second process out.

mod checkpoint;
mod device;
mod frame;
mod home;
mod postgres;
mod raw;
mod schema;
mod snapshot;
mod wal;

use crate::def::registry::{FieldNo, Registry};
use crate::store::Store;
use checkpoint::Checkpoint;
use mbase::{Error, Res, platform};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

pub use checkpoint::Twin;
pub use device::Fault;
pub use home::Home;
pub(crate) use postgres::{Kept, Postgres, Which};
pub(crate) use wal::{Change, Commit};

const SNAPSHOT: &str = "snapshot";
const LOG: &str = "wal";
const NEXT_LOG: &str = "wal.next";

/// A log that has grown by less is not worth a new snapshot.
const MIN_CHECKPOINT: u64 = 16 * 1024 * 1024;
const STACK: usize = 512 * 1024;

pub(crate) struct Files {
    dir: PathBuf,
    device: device::Device,
    /// The file that transactions go into.
    log: wal::Wal,
    /// The length of `wal`, if `log` is `wal.next`.
    old_log: Option<u64>,
    /// The length of the log from which on a new snapshot is due.
    due: u64,
    /// Tells how the snapshot went that is being written.
    writing: Option<Receiver<Res<u64>>>,
    /// Held as long as this exists.
    _lock: File,
}

/// What `Files::open` found.
pub(crate) struct Loaded {
    pub store: Store,
    /// Fields that have no values yet, since the program didn't have them last time.
    pub added: Vec<FieldNo>,
    /// Whether the files describe other models than the program, or there were none.
    pub outdated: bool,
}

impl Files {
    pub fn open(dir: &Path, reg: &Registry) -> Res<(Files, Loaded)> {
        let lock = lock(dir)?;
        let path = dir.join(SNAPSHOT);
        let (mut raw, snapshot_len) = if path.as_path().exists() {
            snapshot::read(path.as_path())?
        } else {
            (raw::Raw::default(), 0)
        };
        let device = device::Device::default();
        let mut log = wal::Wal::open(dir.join(LOG).as_path(), &device, &mut raw)?;
        let mut old_log = None;
        let next = dir.join(NEXT_LOG);
        if next.as_path().exists() {
            old_log = Some(log.len());
            log = wal::Wal::open(next.as_path(), &device, &mut raw)?;
        }
        let now = schema::Schema::of(reg)?;
        let outdated = raw.schema != now;
        let (store, added) = raw.into_store(reg)?;
        let files = Files {
            dir: dir.to_path_buf(),
            device,
            log,
            old_log,
            // After a crash in the middle of a snapshot, the next one puts the two logs right.
            due: match old_log {
                Some(_) => 0,
                None => snapshot_len.max(MIN_CHECKPOINT),
            },
            writing: None,
            _lock: lock,
        };
        let loaded = Loaded {
            store,
            added,
            outdated,
        };
        Ok((files, loaded))
    }

    /// All records in the files, whatever models they have. The folder has to be locked.
    fn read(dir: &Path) -> Res<raw::Raw> {
        let mut raw = raw::Raw::default();
        if dir.join(SNAPSHOT).as_path().exists() {
            raw = snapshot::read(dir.join(SNAPSHOT).as_path())?.0;
        }
        for name in [LOG, NEXT_LOG] {
            let path = dir.join(name);
            if path.as_path().exists() {
                wal::Wal::open(path.as_path(), &device::Device::default(), &mut raw)?;
            }
        }
        Ok(raw)
    }

    /// Returns when the commit is safely on the disk.
    pub fn append(&mut self, commit: &Commit) -> Res<()> {
        self.log.append(&self.device, commit)
    }

    pub fn simulate(&mut self, fault: Fault) {
        self.device.simulate(fault);
    }

    /// How much there would be to read again after a restart.
    fn logged(&self) -> u64 {
        self.log.len().saturating_add(self.old_log.unwrap_or(0))
    }

    /// Begins a new snapshot in another thread if one is due, and takes note of one that is complete. The error is that
    /// of a snapshot. The transactions are safe in the log then, it only grows.
    pub fn tend(&mut self, reg: &Registry, store: &Store) -> Res<()> {
        if let Some(writing) = &self.writing {
            match writing.try_recv() {
                Ok(result) => self.finish(result)?,
                Err(TryRecvError::Disconnected) => self.finish(Err(cut_off()))?,
                Err(TryRecvError::Empty) => return Ok(()),
            }
        }
        if self.logged() > self.due {
            let checkpoint = self.begin(reg, store)?;
            platform::spawn_named("snapshot", STACK, move || checkpoint.run())?;
        }
        Ok(())
    }

    /// From here on transactions go into another file, and all that was before is in what this gives.
    pub fn begin(&mut self, reg: &Registry, store: &Store) -> Res<Checkpoint> {
        let result = schema::Schema::of(reg).and_then(|schema| {
            self.change_log()?;
            Ok(schema)
        });
        let schema = match result {
            Ok(schema) => schema,
            Err(error) => {
                self.put_off();
                return Err(error);
            }
        };
        let (sender, receiver) = channel();
        self.writing = Some(receiver);
        let dir = self.dir.as_path();
        Ok(Checkpoint::new(dir, &self.device, schema, store, sender))
    }

    fn change_log(&mut self) -> Res<()> {
        self.log.check()?;
        // After a snapshot that failed, the old log is still needed. Then the present one goes on, and the start skips
        // what the snapshot has of it.
        if self.old_log.is_some() {
            return Ok(());
        }
        let dir = self.dir.as_path();
        let next = wal::Wal::create(dir.join(NEXT_LOG).as_path(), &self.device)?;
        // A transaction in a file whose name got lost would be lost too.
        self.device.sync(&File::open(dir)?)?;
        self.old_log = Some(self.log.len());
        self.log = next;
        Ok(())
    }

    /// Waits for the snapshot that is being written, if there is one.
    pub fn wait(&mut self) -> Res<()> {
        match &self.writing {
            Some(writing) => {
                let result = writing.recv().unwrap_or_else(|_| Err(cut_off()));
                self.finish(result)
            }
            None => Ok(()),
        }
    }

    fn finish(&mut self, result: Res<u64>) -> Res<()> {
        self.writing = None;
        match result {
            Ok(size) => {
                self.old_log = None;
                self.due = size.max(MIN_CHECKPOINT);
                platform::log("info", &format!("wrote a snapshot of {size} bytes"));
                Ok(())
            }
            Err(error) => {
                self.put_off();
                Err(error)
            }
        }
    }

    /// On a full disk, trying again after each transaction would only make it worse.
    fn put_off(&mut self) {
        self.due = self.logged().saturating_add(MIN_CHECKPOINT);
    }
}

/// Whoever opens the folder next must not find somebody still writing there.
impl Drop for Files {
    fn drop(&mut self) {
        let _ = self.wait();
    }
}

/// Keeps a second program out of the folder, which is made if it isn't there.
fn lock(dir: &Path) -> Res<File> {
    let lock = fs::create_dir_all(dir)
        .and_then(|()| open_private(dir.join("lock").as_path()))
        .map_err(|error| Error::Storage(format!("{}: {error}", dir.display())))?;
    lock.try_lock().map_err(|_| {
        Error::Storage(format!("{}: 다른 프로세스가 쓰고 있습니다.", dir.display()))
    })?;
    Ok(lock)
}

fn cut_off() -> Error {
    Error::Storage("스냅숏을 쓰다가 멈췄습니다.".to_string())
}

/// Only the user who runs the program can read the files.
fn open_private(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)
}

fn damaged(path: &Path, what: &str) -> Error {
    Error::Storage(format!("{} 파일이 손상되었습니다: {what}", path.display()))
}
