//! Pieces of a file that show by themselves whether they are complete.
//!
//! `mark(4) length(4) number(8) check of these(8) payload check of all(32)`

use crate::crew::share_out;
use mbase::crypto::Sha256;
use mbase::{Error, Res};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

const MARK: [u8; 4] = [b'M', b'D', b'G', 1];
const HEAD: usize = 16;
const HEAD_CHECK: usize = 8;
const CHECK: usize = 32;
/// About so many bytes are in memory at a time.
const BATCH: usize = 32 * 1024 * 1024;

pub(super) struct Frame<'b> {
    pub number: u64,
    pub payload: &'b [u8],
}

pub(super) fn put_frame(out: &mut Vec<u8>, number: u64, payload: &[u8]) -> Res<()> {
    let len = u32::try_from(payload.len())
        .map_err(|_| Error::Invalid("한 번에 저장하기에는 자료가 너무 많습니다.".to_string()))?;
    let mut head = MARK.to_vec();
    head.extend_from_slice(&len.to_le_bytes());
    head.extend_from_slice(&number.to_le_bytes());
    out.extend_from_slice(&head);
    out.extend_from_slice(&head_check(&head));
    out.extend_from_slice(payload);
    out.extend_from_slice(&check(&head, payload));
    Ok(())
}

struct Head {
    len: usize,
    number: u64,
}

impl Head {
    /// How many bytes the whole frame takes.
    fn size(&self) -> Option<usize> {
        (HEAD + HEAD_CHECK + CHECK).checked_add(self.len)
    }
}

fn read_head(bytes: &[u8]) -> Option<Head> {
    let (head, rest) = bytes.split_at_checked(HEAD)?;
    let (mark, fields) = head.split_first_chunk::<4>()?;
    let (len, number) = fields.split_first_chunk::<4>()?;
    let number = number.first_chunk::<8>()?;
    if *mark != MARK || *rest.first_chunk::<HEAD_CHECK>()? != head_check(head) {
        return None;
    }
    Some(Head {
        len: usize::try_from(u32::from_le_bytes(*len)).ok()?,
        number: u64::from_le_bytes(*number),
    })
}

/// The frame at the start of `bytes`, if there is a complete one.
pub(super) fn read_frame(bytes: &[u8]) -> Option<Frame<'_>> {
    let head = read_head(bytes)?;
    let (start, rest) = bytes.split_at_checked(HEAD + HEAD_CHECK)?;
    let (payload, rest) = rest.split_at_checked(head.len)?;
    let known = rest.first_chunk::<CHECK>()?;
    if *known != check(start.get(..HEAD)?, payload) {
        return None;
    }
    Some(Frame {
        number: head.number,
        payload,
    })
}

/// Goes through the frames of a file from its start.
pub(super) struct Frames {
    file: File,
    len: u64,
    /// Behind the last frame that could be read.
    place: u64,
}

impl Frames {
    pub fn new(file: File) -> Res<Frames> {
        let len = file.metadata()?.len();
        Ok(Frames {
            file,
            len,
            place: 0,
        })
    }

    /// Where the frames end that were read so far.
    pub fn place(&self) -> u64 {
        self.place
    }

    /// What `read` makes of the next frames, which it gets with all their bytes. It gives `None` for one that is not
    /// complete, and nothing comes after that. Empty at the end.
    pub fn next_batch<T>(&mut self, read: fn(Vec<u8>) -> Option<Res<T>>) -> Res<Vec<T>>
    where
        T: Send + 'static,
    {
        let mut size = 0_usize;
        let mut sizes = Vec::new();
        let mut frames = Vec::new();
        self.file.seek(SeekFrom::Start(self.place))?;
        while size < BATCH {
            let Some(frame) = self.next_frame(size)? else {
                break;
            };
            size = size.saturating_add(frame.len());
            sizes.push(frame.len());
            frames.push(frame);
        }
        let mut batch = Vec::new();
        for (result, size) in share_out(frames, size, read)?.into_iter().zip(sizes) {
            let Some(result) = result else {
                break;
            };
            batch.push(result?);
            let size = u64::try_from(size).map_err(|_| Error::Overflow)?;
            self.place = self.place.saturating_add(size);
        }
        Ok(batch)
    }

    /// The bytes of the next frame, if the file has so many. `before` counts those since `place`.
    fn next_frame(&mut self, before: usize) -> Res<Option<Vec<u8>>> {
        let before = u64::try_from(before).map_err(|_| Error::Overflow)?;
        let start = self.place.saturating_add(before);
        let left = usize::try_from(self.len.saturating_sub(start)).map_err(|_| Error::Overflow)?;
        if left < HEAD + HEAD_CHECK {
            return Ok(None);
        }
        let mut bytes = vec![0; HEAD + HEAD_CHECK];
        self.file.read_exact(&mut bytes)?;
        let Some(size) = read_head(&bytes).and_then(|head| head.size()) else {
            return Ok(None);
        };
        if left < size {
            return Ok(None);
        }
        bytes.resize(size, 0);
        if let Some(rest) = bytes.get_mut(HEAD + HEAD_CHECK..) {
            self.file.read_exact(rest)?;
        }
        Ok(Some(bytes))
    }

    /// All that comes after the frames that were read.
    pub fn rest(&mut self) -> Res<Vec<u8>> {
        let mut bytes = Vec::new();
        self.file.seek(SeekFrom::Start(self.place))?;
        self.file.read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    pub fn into_file(self) -> File {
        self.file
    }
}

/// Whether a complete frame starts anywhere in these bytes.
pub(super) fn has_frame(bytes: &[u8]) -> bool {
    let mut rest = bytes;
    while let Some((_, next)) = rest.split_first() {
        if rest.starts_with(&MARK) && read_frame(rest).is_some() {
            return true;
        }
        rest = next;
    }
    false
}

fn head_check(head: &[u8]) -> [u8; HEAD_CHECK] {
    let full = mbase::crypto::sha256(head);
    full.first_chunk::<HEAD_CHECK>()
        .copied()
        .unwrap_or_default()
}

fn check(head: &[u8], payload: &[u8]) -> [u8; CHECK] {
    let mut hash = Sha256::new();
    hash.update(head);
    hash.update(payload);
    hash.finish()
}
