use super::device::Device;
use super::frame::{Frames, has_frame, put_frame, read_frame};
use super::raw::Raw;
use super::{damaged, open_private};
use crate::def::registry::ModelNo;
use crate::store::Row;
use crate::store::code::{Reader, put_int, put_len};
use mbase::{Error, Res, platform};
use std::fs::File;
use std::path::Path;

/// What one transaction did.
pub(crate) struct Commit {
    /// One more than that of the transaction before.
    pub seq: i64,
    pub changes: Vec<Change>,
}

pub(crate) enum Change {
    /// The whole row, new or changed.
    Put {
        model: ModelNo,
        id: i64,
        row: Row,
    },
    Remove {
        model: ModelNo,
        id: i64,
    },
    Next {
        model: ModelNo,
        next_id: i64,
    },
}

pub(super) struct Wal {
    file: File,
    len: u64,
    /// After some failures the end of the file isn't known, so nothing more can be written.
    broken: bool,
}

impl Wal {
    /// Repeats all transactions that the snapshot doesn't have yet. What a crash cut off in the middle was never
    /// confirmed to anybody, so it is dropped. Damage before the last transaction is another matter.
    pub fn open(path: &Path, device: &Device, raw: &mut Raw) -> Res<Wal> {
        let mut frames = Frames::new(open_private(path)?)?;
        loop {
            let batch = frames.next_batch(read_commit)?;
            if batch.is_empty() {
                break;
            }
            for commit in batch {
                // A snapshot has it already.
                if commit.seq <= raw.commits {
                    continue;
                }
                if Some(commit.seq) != raw.commits.checked_add(1) {
                    return Err(damaged(path, "거래가 빠져 있습니다."));
                }
                raw.replay(commit)?;
            }
        }
        let rest = frames.rest()?;
        if has_frame(&rest) {
            return Err(damaged(path, "중간의 거래를 읽을 수 없습니다."));
        }
        let mut wal = Wal {
            len: frames.place(),
            file: frames.into_file(),
            broken: false,
        };
        if !rest.is_empty() {
            platform::log(
                "warning",
                &format!(
                    "{}: dropped {} bytes of an unfinished transaction",
                    path.display(),
                    rest.len()
                ),
            );
            wal.cut(device, wal.len)?;
            device.sync(&wal.file)?;
        }
        Ok(wal)
    }

    /// An empty one. If there is a file already, it has nothing that anybody needs.
    pub fn create(path: &Path, device: &Device) -> Res<Wal> {
        let mut file = open_private(path)?;
        device.cut(&mut file, 0)?;
        Ok(Wal {
            file,
            len: 0,
            broken: false,
        })
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    /// Whether more can be written.
    pub fn check(&self) -> Res<()> {
        if self.broken {
            return Err(Error::Storage(
                "저장 장치 오류로 쓰기를 멈췄습니다.".to_string(),
            ));
        }
        Ok(())
    }

    /// If this fails, the transaction isn't in the file either, unless the file can't even be cut any more.
    pub fn append(&mut self, device: &Device, commit: &Commit) -> Res<()> {
        self.check()?;
        let mut bytes = Vec::new();
        let seq = u64::try_from(commit.seq).map_err(|_| Error::Overflow)?;
        put_frame(&mut bytes, seq, &commit.payload())?;
        if let Err(error) = device.write(&mut self.file, &bytes) {
            // Without a clean end the next transaction would be taken for damage.
            self.broken = self.cut(device, self.len).is_err();
            return Err(error);
        }
        if let Err(error) = device.sync(&self.file) {
            // The system may have thrown the data away and still say that the next attempt went well.
            self.broken = true;
            // The user is told that nothing was saved, so it must not come back after a restart.
            let _ = self.cut(device, self.len);
            return Err(error);
        }
        let size = u64::try_from(bytes.len()).map_err(|_| Error::Overflow)?;
        self.len = self.len.saturating_add(size);
        Ok(())
    }

    fn cut(&mut self, device: &Device, len: u64) -> Res<()> {
        device.cut(&mut self.file, len)?;
        self.len = len;
        Ok(())
    }
}

fn read_commit(bytes: Vec<u8>) -> Option<Res<Commit>> {
    let frame = read_frame(&bytes)?;
    let seq = i64::try_from(frame.number).map_err(|_| Error::Overflow);
    Some(seq.and_then(|seq| Commit::read(seq, frame.payload)))
}

impl Commit {
    fn payload(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for change in &self.changes {
            match change {
                Change::Put { model, id, row } => {
                    out.push(1);
                    put_len(&mut out, model.0);
                    put_int(&mut out, i128::from(*id));
                    row.put(&mut out);
                }
                Change::Remove { model, id } => {
                    out.push(2);
                    put_len(&mut out, model.0);
                    put_int(&mut out, i128::from(*id));
                }
                Change::Next { model, next_id } => {
                    out.push(3);
                    put_len(&mut out, model.0);
                    put_int(&mut out, i128::from(*next_id));
                }
            }
        }
        out
    }

    fn read(seq: i64, payload: &[u8]) -> Res<Commit> {
        let mut reader = Reader::new(payload);
        let mut changes = Vec::new();
        while !reader.is_done() {
            let kind = reader.byte()?;
            let model = ModelNo(reader.len()?);
            let id = reader.int()?;
            changes.push(match kind {
                1 => Change::Put {
                    model,
                    id,
                    row: Row::read(&mut reader)?,
                },
                2 => Change::Remove { model, id },
                3 => Change::Next { model, next_id: id },
                _ => return Err(Error::Storage("알 수 없는 기록입니다.".to_string())),
            });
        }
        Ok(Commit { seq, changes })
    }
}
