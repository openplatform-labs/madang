//! Messages: a letter, four bytes for the length, and the rest.

use crate::trouble::{Reply, Trouble, odd};
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::ops::Range;

const CHUNK: usize = 256 * 1024;
/// No record is that long, so this is no message.
const MOST: usize = 64 * 1024 * 1024;

pub(crate) struct Wire {
    stream: TcpStream,
    /// What has come. Before `place` it is done with.
    held: Vec<u8>,
    place: usize,
    chunk: Vec<u8>,
    out: Vec<u8>,
}

impl Wire {
    pub fn new(stream: TcpStream) -> Wire {
        Wire {
            stream,
            held: Vec::new(),
            place: 0,
            chunk: vec![0; CHUNK],
            out: Vec::new(),
        }
    }

    pub fn waiting(&self) -> usize {
        self.out.len()
    }

    /// Only takes note of it. `send` sends it. The letter 0 is for the first message, which has none.
    pub fn put<F: FnOnce(&mut Vec<u8>)>(&mut self, letter: u8, fill: F) -> Reply<()> {
        if letter != 0 {
            self.out.push(letter);
        }
        let start = self.out.len();
        self.out.extend_from_slice(&[0; 4]);
        fill(&mut self.out);
        let size = self.out.len().saturating_sub(start);
        let size = i32::try_from(size)
            .map_err(|_| Trouble::Lost("a message that is too long".to_string()))?;
        let length = self.out.get_mut(start..start.saturating_add(4));
        if let Some(length) = length {
            length.copy_from_slice(&size.to_be_bytes());
        }
        Ok(())
    }

    /// Forgets what wasn't sent.
    pub fn forget(&mut self) {
        self.out.clear();
    }

    pub fn send(&mut self) -> Reply<()> {
        (&self.stream).write_all(&self.out)?;
        self.out.clear();
        Ok(())
    }

    /// The letter of the next message and where its content is, until the next call.
    pub fn next(&mut self) -> Reply<(u8, Range<usize>)> {
        self.hold(5)?;
        let mut head = Taker::new(self.held.get(self.place..).unwrap_or_default());
        let letter = head.take(1)?.first().copied().unwrap_or(0);
        let length = usize::try_from(head.long()?).unwrap_or(0);
        if !(4..=MOST).contains(&length) {
            return Err(odd("a message of an impossible length"));
        }
        let whole = length.saturating_add(1);
        self.hold(whole)?;
        let start = self.place.saturating_add(5);
        let end = self.place.saturating_add(whole);
        self.place = end;
        Ok((letter, start..end))
    }

    pub fn content(&self, part: Range<usize>) -> &[u8] {
        self.held.get(part).unwrap_or_default()
    }

    /// Reads until so many bytes are there.
    fn hold(&mut self, count: usize) -> Reply<()> {
        if self.held.len().saturating_sub(self.place) >= count {
            return Ok(());
        }
        let rest = self.held.split_off(self.place.min(self.held.len()));
        self.held.clear();
        self.held.extend_from_slice(&rest);
        self.place = 0;
        while self.held.len() < count {
            let size = match (&self.stream).read(&mut self.chunk) {
                Ok(0) => return Err(Trouble::Lost("the server hung up".to_string())),
                Ok(size) => size,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) => return Err(Trouble::from(error)),
            };
            self.held
                .extend_from_slice(self.chunk.get(..size).unwrap_or_default());
        }
        Ok(())
    }
}

/// Takes the content of a message apart.
pub(crate) struct Taker<'b> {
    rest: &'b [u8],
}

impl<'b> Taker<'b> {
    pub fn new(bytes: &'b [u8]) -> Taker<'b> {
        Taker { rest: bytes }
    }

    pub fn rest(&self) -> &'b [u8] {
        self.rest
    }

    pub fn take(&mut self, count: usize) -> Reply<&'b [u8]> {
        let parts = self.rest.split_at_checked(count);
        let (taken, rest) = parts.ok_or_else(|| odd("it ends too early"))?;
        self.rest = rest;
        Ok(taken)
    }

    pub fn long(&mut self) -> Reply<i32> {
        let bytes = self.take(4)?.first_chunk::<4>().copied();
        Ok(i32::from_be_bytes(bytes.unwrap_or_default()))
    }

    pub fn short(&mut self) -> Reply<i16> {
        let bytes = self.take(2)?.first_chunk::<2>().copied();
        Ok(i16::from_be_bytes(bytes.unwrap_or_default()))
    }

    /// Up to the next zero.
    pub fn text(&mut self) -> Reply<&'b str> {
        let end = self.rest.iter().position(|byte| *byte == 0);
        let text = self.take(end.ok_or_else(|| odd("a text without an end"))?)?;
        self.take(1)?;
        std::str::from_utf8(text).map_err(|_| odd("a text that isn't UTF-8"))
    }
}

/// A text with its zero. One inside of it would end it early, so it is left out.
pub(crate) fn put_text(out: &mut Vec<u8>, text: &str) {
    out.extend(text.bytes().filter(|byte| *byte != 0));
    out.push(0);
}

pub(crate) fn put_short(out: &mut Vec<u8>, number: usize) {
    let number = u16::try_from(number).unwrap_or(u16::MAX);
    out.extend_from_slice(&number.to_be_bytes());
}
