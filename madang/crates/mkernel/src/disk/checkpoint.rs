//! A new snapshot, written while work goes on.
//!
//! The log changes its file first: transactions go into `wal.next` from then on, and `wal` has only what the new snapshot
//! will have too. Once that is in its place, `wal.next` becomes the new `wal`. Whatever is there after a crash, reading
//! `snapshot`, `wal` and `wal.next` in this order and skipping what was read already gives every transaction once.

use super::device::Device;
use super::raw::Raw;
use super::schema::Schema;
use super::{LOG, NEXT_LOG, SNAPSHOT, snapshot};
use crate::def::registry::Registry;
use crate::store::{Rows, Store};
use mbase::Res;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};

/// All records at one moment. The store goes on with the same pages of rows, and copies those that it changes.
pub(crate) struct Checkpoint {
    dir: PathBuf,
    device: Device,
    pub(super) schema: Schema,
    pub(super) commits: i64,
    /// The next id and the rows of each table.
    pub(super) tables: Vec<(i64, Rows)>,
    /// Gets the size of the new snapshot when all is done.
    done: Sender<Res<u64>>,
}

impl Checkpoint {
    pub(super) fn new(
        dir: &Path,
        device: &Device,
        schema: Schema,
        store: &Store,
        done: Sender<Res<u64>>,
    ) -> Checkpoint {
        let tables = store.tables.iter();
        Checkpoint {
            dir: dir.to_path_buf(),
            device: device.clone(),
            schema,
            commits: store.commits,
            tables: tables
                .map(|table| (table.next_id, table.rows.clone()))
                .collect(),
            done,
        }
    }

    pub fn run(mut self) {
        let new = self.dir.as_path().join("snapshot.new");
        let result = self.replace(new.as_path());
        if result.is_err() {
            let _ = fs::remove_file(new.as_path());
        }
        // Changing a row is quicker when nobody shares its page any more.
        self.tables.clear();
        // Nobody may be waiting any more.
        let _ = self.done.send(result);
    }

    fn replace(&self, new: &Path) -> Res<u64> {
        let dir = self.dir.as_path();
        let size = snapshot::write(new, &self.device, self)?;
        self.device.rename(new, dir.join(SNAPSHOT).as_path())?;
        // Until the disk has this name for sure, the old log is needed.
        self.device.sync(&File::open(dir)?)?;
        let next = dir.join(NEXT_LOG);
        self.device
            .rename(next.as_path(), dir.join(LOG).as_path())?;
        Ok(size)
    }
}

/// The records at one moment, for another folder. It takes no time worth speaking of to make one, and `write` needs nothing
/// of the database any more.
pub struct Twin(Checkpoint);

impl Twin {
    pub(super) fn of(dir: &Path, raw: &Raw) -> Twin {
        let tables = raw.tables.iter();
        let (done, _) = channel();
        Twin(Checkpoint {
            dir: dir.to_path_buf(),
            device: Device::default(),
            schema: raw.schema.clone(),
            commits: raw.commits,
            tables: tables.map(|it| (it.next_id, it.rows.clone())).collect(),
            done,
        })
    }

    pub(crate) fn new(dir: &Path, reg: &Registry, store: &Store) -> Res<Twin> {
        let (schema, device) = (Schema::of(reg)?, Device::default());
        let (done, _) = channel();
        Ok(Twin(Checkpoint::new(dir, &device, schema, store, done)))
    }

    /// Nothing else may be in the folder. `Db::open` can open it then.
    pub fn write(&self) -> Res<()> {
        let dir = self.0.dir.as_path();
        fs::create_dir_all(dir)?;
        snapshot::write(dir.join(SNAPSHOT).as_path(), &self.0.device, &self.0)?;
        Ok(())
    }
}
