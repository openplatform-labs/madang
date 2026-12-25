use super::code::{Reader, put_len, put_value, unreadable};
use super::seen::Seen;
use crate::value::Value;
use mbase::{Error, Res};
use std::fmt;

/// The size of a value that is too long for one byte. Its own bytes tell the size then.
const LONG: u8 = u8::MAX;

/// The stored values of a record, by `FieldDef::slot`. The first is its id.
///
/// To find a value among many, adding up the sizes of those before it takes hardly any time, while going from one to
/// the next would be the most work of a search.
#[derive(Clone)]
pub(crate) struct Row {
    /// How many values there are (two bytes), one byte for the size of each, and then the values as `put_value` writes
    /// them. `Null` has the size 0 and no bytes. It never has room for more.
    bytes: Vec<u8>,
}

/// The two halves of a row.
struct Halves<'r> {
    sizes: &'r [u8],
    values: &'r [u8],
}

impl Row {
    pub fn new(values: &[Value]) -> Res<Row> {
        let mut sizes = Vec::new();
        let mut bytes = Vec::new();
        for value in values {
            let start = bytes.len();
            if *value != Value::Null {
                put_value(&mut bytes, value);
            }
            sizes.push(size_byte(bytes.len().saturating_sub(start)));
        }
        Row::join(&sizes, &[&bytes])
    }

    fn join(sizes: &[u8], values: &[&[u8]]) -> Res<Row> {
        let count = u16::try_from(sizes.len()).map_err(|_| Error::Overflow)?;
        let size = values.iter().map(|part| part.len()).sum::<usize>();
        let mut bytes = Vec::with_capacity(size.saturating_add(sizes.len()).saturating_add(2));
        bytes.extend_from_slice(&count.to_le_bytes());
        bytes.extend_from_slice(sizes);
        for part in values {
            bytes.extend_from_slice(part);
        }
        Ok(Row { bytes })
    }

    /// Takes a row out of a file, and makes sure that every value in it can be read.
    pub fn read(reader: &mut Reader) -> Res<Row> {
        let mut sizes = Vec::new();
        let mut bytes = Vec::new();
        for _ in 0..reader.len()? {
            let start = reader.rest();
            let value = reader.next_seen().ok_or_else(unreadable)?;
            if value == Seen::Null {
                sizes.push(0);
                continue;
            }
            if let Seen::Text(text) = value {
                std::str::from_utf8(text).map_err(|_| unreadable())?;
            }
            let size = start.len().saturating_sub(reader.rest().len());
            bytes.extend_from_slice(start.get(..size).unwrap_or_default());
            sizes.push(size_byte(size));
        }
        Row::join(&sizes, &[&bytes])
    }

    /// Writes what `read` takes.
    pub fn put(&self, out: &mut Vec<u8>) {
        let sizes = self.halves().sizes;
        put_len(out, sizes.len());
        for slot in 0..sizes.len() {
            match self.part(slot) {
                Some(part) if !part.is_empty() => out.extend_from_slice(part),
                _ => put_value(out, &Value::Null),
            }
        }
    }

    fn halves(&self) -> Halves<'_> {
        let (count, rest) = self
            .bytes
            .split_first_chunk::<2>()
            .unwrap_or((&[0; 2], &[]));
        let count = usize::from(u16::from_le_bytes(*count));
        let (sizes, values) = rest.split_at_checked(count).unwrap_or_default();
        Halves { sizes, values }
    }

    pub fn get(&self, slot: usize) -> Option<Seen<'_>> {
        let halves = self.halves();
        if *halves.sizes.get(slot)? == 0 {
            return Some(Seen::Null);
        }
        halves.from(slot)?.next_seen()
    }

    /// The bytes of one value.
    pub fn part(&self, slot: usize) -> Option<&[u8]> {
        let halves = self.halves();
        let size = *halves.sizes.get(slot)?;
        let start = halves.from(slot)?;
        start.rest().get(..true_size(size, start)?)
    }

    /// The same row with another value in one slot, if there is such a slot.
    pub fn with(&self, slot: usize, value: &Value) -> Res<Option<Row>> {
        let halves = self.halves();
        let Some(old) = self.part(slot) else {
            return Ok(None);
        };
        let rest = halves.from(slot).map_or(&[][..], |reader| reader.rest());
        let before = halves.values.len().saturating_sub(rest.len());
        let mut new = Vec::new();
        if *value != Value::Null {
            put_value(&mut new, value);
        }
        let mut sizes = halves.sizes.to_vec();
        if let Some(size) = sizes.get_mut(slot) {
            *size = size_byte(new.len());
        }
        let before = halves.values.get(..before).unwrap_or_default();
        let behind = rest.get(old.len()..).unwrap_or_default();
        Row::join(&sizes, &[before, &new, behind]).map(Some)
    }

    /// All values in the order of their slots.
    pub fn cells(&self) -> Cells<'_> {
        let halves = self.halves();
        Cells {
            sizes: halves.sizes.iter(),
            values: Reader::new(halves.values),
        }
    }

    pub fn values(&self) -> Vec<Value> {
        self.cells().map(|cell| cell.value()).collect()
    }
}

fn size_byte(size: usize) -> u8 {
    u8::try_from(size).unwrap_or(LONG)
}

/// The size of the value that starts here.
fn true_size(size: u8, start: Reader) -> Option<usize> {
    if size < LONG {
        return Some(usize::from(size));
    }
    let mut end = start;
    end.pass()?;
    start.rest().len().checked_sub(end.rest().len())
}

impl<'r> Halves<'r> {
    /// The values from this slot on.
    fn from(&self, slot: usize) -> Option<Reader<'r>> {
        let (before, _) = self.sizes.split_at_checked(slot)?;
        // 65,535 sizes can't wrap. An addition that looks for it would take one size at a time.
        let add = |sum: u32, size: &u8| sum.wrapping_add(u32::from(*size));
        let start = before.iter().fold(0, add);
        let mut start = usize::try_from(start).ok()?;
        if start >= usize::from(LONG) && before.contains(&LONG) {
            start = 0;
            for size in before {
                let here = Reader::new(self.values.get(start..)?);
                start = start.checked_add(true_size(*size, here)?)?;
            }
        }
        Some(Reader::new(self.values.get(start..)?))
    }
}

impl fmt::Debug for Row {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.values().fmt(f)
    }
}

pub(crate) struct Cells<'r> {
    sizes: std::slice::Iter<'r, u8>,
    values: Reader<'r>,
}

impl<'r> Iterator for Cells<'r> {
    type Item = Seen<'r>;

    fn next(&mut self) -> Option<Seen<'r>> {
        match self.sizes.next()? {
            0 => Some(Seen::Null),
            _ => self.values.next_seen(),
        }
    }
}
