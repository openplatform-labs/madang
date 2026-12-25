//! A new snapshot, written while work goes on.
//!
//! The log changes its file first: transactions go into `wal.next` from then on, and `wal` has only what the new snapshot
//! will have too. Once that is in its place, `wal.next` becomes the new `wal`. Whatever is there after a crash, reading
//! `snapshot`, `wal` and `wal.next` in this order and skipping what was read already gives every transaction once.

use super::device::Device;
use super::schema::Schema;
use super::{LOG, NEXT_LOG, SNAPSHOT, snapshot};
use crate::store::{Rows, Store};
use mbase::Res;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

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
