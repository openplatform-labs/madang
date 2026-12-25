//! A snapshot is a row of frames: the schema, pieces of tables, and an end that says how many records there are.

use super::checkpoint::Checkpoint;
use super::device::Device;
use super::frame::{Frames, put_frame, read_frame};
use super::raw::{Raw, RawTable};
use super::schema::Schema;
use super::{damaged, open_private};
use crate::store::Row;
use crate::store::code::{Reader, put_int, put_len};
use mbase::{Error, Res};
use std::fs::File;
use std::path::Path;

const FORMAT: i64 = 1;
/// Pieces of about this size keep little in memory at a time.
const PIECE: usize = 1024 * 1024;

/// The rest of a file that is too large to go to the disk at once would keep the log waiting.
const SYNC: usize = 4 * 1024 * 1024;

struct Writer<'d> {
    device: &'d Device,
    file: File,
    frames: u64,
    size: u64,
    /// How much isn't on the disk yet.
    open: usize,
}

impl Writer<'_> {
    fn put(&mut self, payload: &[u8]) -> Res<()> {
        let mut bytes = Vec::new();
        put_frame(&mut bytes, self.frames, payload)?;
        self.device.write(&mut self.file, &bytes)?;
        self.frames = self.frames.checked_add(1).ok_or(Error::Overflow)?;
        let size = u64::try_from(bytes.len()).map_err(|_| Error::Overflow)?;
        self.size = self.size.saturating_add(size);
        self.open = self.open.saturating_add(bytes.len());
        if self.open >= SYNC {
            self.sync()?;
        }
        Ok(())
    }

    fn sync(&mut self) -> Res<()> {
        self.open = 0;
        self.device.sync(&self.file)
    }
}

/// Gives the size of the file, which is on the disk by then.
pub(super) fn write(path: &Path, device: &Device, records: &Checkpoint) -> Res<u64> {
    let mut file = open_private(path)?;
    device.cut(&mut file, 0)?;
    let mut writer = Writer {
        device,
        file,
        frames: 0,
        size: 0,
        open: 0,
    };
    let mut head = Vec::new();
    put_int(&mut head, i128::from(FORMAT));
    put_int(&mut head, i128::from(records.commits));
    records.schema.put(&mut head);
    for (next_id, _) in &records.tables {
        put_int(&mut head, i128::from(*next_id));
    }
    writer.put(&head)?;
    let mut count = 0_usize;
    for (model, (_, rows)) in records.tables.iter().enumerate() {
        let mut piece = Vec::new();
        for (id, row) in rows.iter() {
            if piece.is_empty() {
                put_len(&mut piece, model);
            }
            put_int(&mut piece, i128::from(id));
            row.put(&mut piece);
            count = count.saturating_add(1);
            if piece.len() >= PIECE {
                writer.put(&piece)?;
                piece.clear();
            }
        }
        if !piece.is_empty() {
            writer.put(&piece)?;
        }
    }
    let mut end = Vec::new();
    put_len(&mut end, records.tables.len());
    put_len(&mut end, count);
    writer.put(&end)?;
    writer.sync()?;
    Ok(writer.size)
}

/// What a frame has.
struct Part {
    number: u64,
    content: Content,
}

enum Content {
    /// Some records of the table with this number.
    Records(usize, Vec<(i64, Row)>),
    /// The start and the end of the file.
    Other(Vec<u8>),
}

fn read_part(bytes: Vec<u8>) -> Option<Res<Part>> {
    let frame = read_frame(&bytes)?;
    let records = if frame.number > 0 {
        read_records(frame.payload).ok()
    } else {
        None
    };
    Some(Ok(Part {
        number: frame.number,
        content: match records {
            Some((model, records)) => Content::Records(model, records),
            None => Content::Other(frame.payload.to_vec()),
        },
    }))
}

fn read_records(payload: &[u8]) -> Res<(usize, Vec<(i64, Row)>)> {
    let mut reader = Reader::new(payload);
    let model = reader.len()?;
    let mut records = Vec::new();
    while !reader.is_done() {
        records.push((reader.int()?, Row::read(&mut reader)?));
    }
    Ok((model, records))
}

/// Gives the records and the size of the file.
pub(super) fn read(path: &Path) -> Res<(Raw, u64)> {
    let mut frames = Frames::new(File::open(path)?)?;
    let mut raw: Option<Raw> = None;
    let mut end: Option<Vec<u8>> = None;
    let mut parts = 0_u64;
    let mut count = 0_usize;
    loop {
        let batch = frames.next_batch(read_part)?;
        if batch.is_empty() {
            break;
        }
        for part in batch {
            if part.number != parts || end.is_some() {
                return Err(damaged(path, "빠진 부분이 있습니다."));
            }
            parts = parts.saturating_add(1);
            match (part.content, &mut raw) {
                (Content::Other(head), None) => raw = Some(read_head(path, &head)?),
                (Content::Other(rest), Some(_)) => end = Some(rest),
                (Content::Records(..), None) => return Err(damaged(path, "내용이 없습니다.")),
                (Content::Records(model, records), Some(raw)) => {
                    let table = raw.tables.get_mut(model);
                    let table = table.ok_or_else(|| damaged(path, "없는 표가 있습니다."))?;
                    count = count.saturating_add(records.len());
                    for (id, row) in records {
                        table.rows.insert(id, row)?;
                    }
                }
            }
        }
    }
    if !frames.rest()?.is_empty() {
        return Err(damaged(path, "읽을 수 없는 부분이 있습니다."));
    }
    let (Some(raw), Some(end)) = (raw, end) else {
        return Err(damaged(path, "내용이 없습니다."));
    };
    let mut reader = Reader::new(&end);
    if reader.len()? != raw.tables.len() || reader.len()? != count {
        return Err(damaged(path, "끝까지 저장되지 않았습니다."));
    }
    Ok((raw, frames.place()))
}

fn read_head(path: &Path, head: &[u8]) -> Res<Raw> {
    let mut reader = Reader::new(head);
    if reader.int()? != FORMAT {
        return Err(damaged(path, "이 프로그램이 모르는 형식입니다."));
    }
    let commits = reader.int()?;
    let schema = Schema::read(&mut reader)?;
    let mut tables = Vec::new();
    for _ in &schema.models {
        tables.push(RawTable {
            next_id: reader.int()?,
            ..RawTable::default()
        });
    }
    Ok(Raw {
        schema,
        tables,
        commits,
    })
}
