//! Numbers and values as bytes, the same in memory and in the files. Numbers take as few bytes as they need.

use super::seen::{Ids, Seen};
use crate::value::Value;
use mbase::{Date, DateTime, Dec, Error, Res};

pub(crate) fn put_uint(out: &mut Vec<u8>, value: u128) {
    let mut rest = value;
    while rest >= 0x80 {
        out.push(low_bits(rest) | 0x80);
        rest = rest.wrapping_shr(7);
    }
    out.push(low_bits(rest));
}

fn low_bits(value: u128) -> u8 {
    u8::try_from(value & 0x7f).unwrap_or(0)
}

/// Small negative numbers get short too.
pub(crate) fn put_int(out: &mut Vec<u8>, value: i128) {
    let folded = value.wrapping_shl(1) ^ value.wrapping_shr(127);
    put_uint(out, folded.cast_unsigned());
}

pub(crate) fn put_len(out: &mut Vec<u8>, len: usize) {
    put_uint(out, u128::try_from(len).unwrap_or(0));
}

pub(crate) fn put_text(out: &mut Vec<u8>, text: &str) {
    put_len(out, text.len());
    out.extend_from_slice(text.as_bytes());
}

pub(crate) fn put_value(out: &mut Vec<u8>, value: &Value) {
    match value {
        Value::Null => out.push(0),
        Value::Bool(false) => out.push(1),
        Value::Bool(true) => out.push(2),
        Value::Int(value) => {
            out.push(3);
            put_int(out, i128::from(*value));
        }
        Value::Dec(value) => {
            out.push(4);
            put_int(out, value.raw());
        }
        Value::Text(text) => {
            out.push(5);
            put_text(out, text);
        }
        Value::Date(date) => {
            out.push(6);
            put_int(out, i128::from(date.days()));
        }
        Value::DateTime(at) => {
            out.push(7);
            put_int(out, i128::from(at.secs()));
        }
        Value::Ref(id) => {
            out.push(8);
            put_int(out, i128::from(*id));
        }
        Value::Refs(ids) => {
            out.push(9);
            put_len(out, ids.len());
            for id in ids {
                put_int(out, i128::from(*id));
            }
        }
    }
}

/// Reads what the functions above wrote. Nothing it meets makes it fail in another way than by an error.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Reader<'b> {
    rest: &'b [u8],
}

impl<'b> Reader<'b> {
    pub fn new(bytes: &'b [u8]) -> Reader<'b> {
        Reader { rest: bytes }
    }

    pub fn rest(&self) -> &'b [u8] {
        self.rest
    }

    pub fn is_done(&self) -> bool {
        self.rest.is_empty()
    }

    pub fn byte(&mut self) -> Res<u8> {
        self.next_byte().ok_or_else(unreadable)
    }

    pub fn int(&mut self) -> Res<i64> {
        self.next_int().ok_or_else(unreadable)
    }

    pub fn len(&mut self) -> Res<usize> {
        self.next_len().ok_or_else(unreadable)
    }

    pub fn text(&mut self) -> Res<String> {
        let len = self.len()?;
        let bytes = self.take(len).ok_or_else(unreadable)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| unreadable())
    }
}

/// What reads the records in memory gets no errors, since making them would take most of the time.
impl<'b> Reader<'b> {
    fn next_byte(&mut self) -> Option<u8> {
        let (first, rest) = self.rest.split_first()?;
        self.rest = rest;
        Some(*first)
    }

    fn next_uint(&mut self) -> Option<u128> {
        // Nearly all numbers fit into 63 bits, for which this is much quicker.
        let mut low = 0_u64;
        for shift in (0..63).step_by(7) {
            let byte = self.next_byte()?;
            low |= u64::from(byte & 0x7f).wrapping_shl(shift);
            if byte < 0x80 {
                return Some(u128::from(low));
            }
        }
        let mut value = u128::from(low);
        for shift in (63..128).step_by(7) {
            let byte = self.next_byte()?;
            value |= u128::from(byte & 0x7f).wrapping_shl(shift);
            if byte < 0x80 {
                return Some(value);
            }
        }
        None
    }

    fn next_wide_int(&mut self) -> Option<i128> {
        let folded = self.next_uint()?;
        let half = folded.wrapping_shr(1).cast_signed();
        Some(if folded & 1 == 0 { half } else { !half })
    }

    pub fn next_int(&mut self) -> Option<i64> {
        i64::try_from(self.next_wide_int()?).ok()
    }

    pub fn next_len(&mut self) -> Option<usize> {
        usize::try_from(self.next_uint()?).ok()
    }

    fn take(&mut self, len: usize) -> Option<&'b [u8]> {
        let (taken, rest) = self.rest.split_at_checked(len)?;
        self.rest = rest;
        Some(taken)
    }

    /// The next value, which stays where it is.
    pub fn next_seen(&mut self) -> Option<Seen<'b>> {
        Some(match self.next_byte()? {
            0 => Seen::Null,
            1 => Seen::Bool(false),
            2 => Seen::Bool(true),
            3 => Seen::Int(self.next_int()?),
            4 => Seen::Dec(Dec::from_raw(self.next_wide_int()?).ok()?),
            5 => {
                let len = self.next_len()?;
                Seen::Text(self.take(len)?)
            }
            6 => {
                let days = i32::try_from(self.next_int()?).ok()?;
                Seen::Date(Date::from_days(days).ok()?)
            }
            7 => Seen::DateTime(DateTime::from_secs(self.next_int()?).ok()?),
            8 => Seen::Ref(self.next_int()?),
            9 => {
                let start = self.rest;
                for _ in 0..self.next_len()? {
                    self.pass_number()?;
                }
                Seen::Refs(Ids::Packed(start))
            }
            _ => return None,
        })
    }

    /// Goes on behind the next value without a look at it.
    pub fn pass(&mut self) -> Option<()> {
        match self.next_byte()? {
            0..=2 => {}
            3 | 4 | 6..=8 => self.pass_number()?,
            5 => {
                let len = self.next_len()?;
                self.take(len)?;
            }
            9 => {
                for _ in 0..self.next_len()? {
                    self.pass_number()?;
                }
            }
            _ => return None,
        }
        Some(())
    }

    fn pass_number(&mut self) -> Option<()> {
        while self.next_byte()? >= 0x80 {}
        Some(())
    }
}

pub(crate) fn unreadable() -> Error {
    Error::Storage("읽을 수 없는 자료입니다.".to_string())
}
