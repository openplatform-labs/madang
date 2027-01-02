//! Calls the port of the customers over connections that stay open.

use mbase::platform::lock;
use mbase::{Error, Res};
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(20);
const MAX_HEAD: usize = 16 * 1024;
const MAX_BODY: usize = 8 * 1024 * 1024;
const IDLE: usize = 16;
/// Between the tries while it has too much to do.
const WHEN_BUSY: [u64; 4] = [150, 400, 900, 1500];
/// And while nobody answers at all.
const WHEN_LOST: [u64; 2] = [150, 400];

pub struct Told {
    pub status: u16,
    pub body: String,
}

pub struct Upstream {
    place: SocketAddr,
    /// Which site asks.
    code: String,
    idle: Mutex<Vec<TcpStream>>,
    /// Nobody answered the last time, so the next one doesn't try long.
    is_lost: AtomicBool,
}

impl Upstream {
    pub fn new(place: SocketAddr, code: &str) -> Upstream {
        Upstream {
            place,
            code: code.to_string(),
            idle: Mutex::new(Vec::new()),
            is_lost: AtomicBool::new(false),
        }
    }

    /// `again` says that asking twice does no harm. A cart makes one order, so that is true of an order too.
    pub fn ask(&self, path: &str, token: &str, body: &str, again: bool) -> Res<Told> {
        let mut tries: usize = 0;
        loop {
            let told = self.once(path, token, body, again);
            let pause = match &told {
                Ok(told) if told.status != 503 => None,
                // It says so before it does anything.
                Ok(_) => WHEN_BUSY.get(tries),
                Err(_) if !again || self.is_lost.load(Ordering::Relaxed) => None,
                Err(_) => WHEN_LOST.get(tries),
            };
            let Some(pause) = pause else {
                self.is_lost.store(told.is_err(), Ordering::Relaxed);
                return told;
            };
            sleep(Duration::from_millis(*pause));
            tries = tries.saturating_add(1);
        }
    }

    fn once(&self, path: &str, token: &str, body: &str, again: bool) -> Res<Told> {
        let bearer = if token.is_empty() {
            String::new()
        } else {
            format!("Authorization: Bearer {token}\r\n")
        };
        let request = format!(
            "POST /commerce/{path} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Madang: 1\r\nX-Madang-Site: {}\r\nContent-Type: application/json\r\n\
             {bearer}Content-Length: {}\r\n\r\n{body}",
            self.code,
            body.len()
        );
        // One that was idle may have been closed in the meantime, before it read anything.
        let kept = lock(&self.idle).pop();
        if let Some(mut stream) = kept.filter(is_open) {
            match exchange(&mut stream, &request) {
                Ok((told, keeps)) => {
                    self.keep(stream, keeps);
                    return Ok(told);
                }
                // It may have done it already.
                Err(error) if !again => return Err(error),
                Err(_) => {}
            }
        }
        let mut stream = TcpStream::connect_timeout(&self.place, PATIENCE)?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        let (told, keeps) = exchange(&mut stream, &request)?;
        self.keep(stream, keeps);
        Ok(told)
    }

    fn keep(&self, stream: TcpStream, keeps: bool) {
        let mut idle = lock(&self.idle);
        if keeps && idle.len() < IDLE {
            idle.push(stream);
        }
    }
}

/// Nothing may come before a question, so whatever there is to read is the end.
fn is_open(stream: &TcpStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return false;
    }
    let found = stream.peek(&mut [0u8; 1]);
    let is_quiet = found.is_err_and(|error| error.kind() == ErrorKind::WouldBlock);
    is_quiet && stream.set_nonblocking(false).is_ok()
}

fn lost(why: &str) -> Error {
    Error::Storage(format!("the port of the customers: {why}"))
}

fn exchange(stream: &mut TcpStream, request: &str) -> Res<(Told, bool)> {
    stream.write_all(request.as_bytes())?;
    let mut all = Vec::new();
    let mut piece = [0u8; 16 * 1024];
    let (status, length, keeps, start) = loop {
        if let Some(head) = head(&all)? {
            break head;
        }
        if all.len() > MAX_HEAD {
            return Err(lost("the head is too long"));
        }
        more(stream, &mut piece, &mut all)?;
    };
    let end = start.saturating_add(length);
    while all.len() < end {
        more(stream, &mut piece, &mut all)?;
    }
    let body = all.get(start..end).ok_or_else(|| lost("no body"))?;
    let body = String::from_utf8(body.to_vec()).map_err(|_| lost("no text"))?;
    Ok((Told { status, body }, keeps))
}

fn more(stream: &mut TcpStream, piece: &mut [u8], all: &mut Vec<u8>) -> Res<()> {
    let count = stream.read(piece)?;
    if count == 0 {
        return Err(lost("it hung up"));
    }
    all.extend(piece.iter().take(count));
    Ok(())
}

/// The status, the length of the body, whether the connection stays, and where the body starts.
fn head(all: &[u8]) -> Res<Option<(u16, usize, bool, usize)>> {
    let Some(end) = all.windows(4).position(|four| four == b"\r\n\r\n") else {
        return Ok(None);
    };
    let text = all.get(..end).unwrap_or_default();
    let text = std::str::from_utf8(text).map_err(|_| lost("a strange head"))?;
    let mut lines = text.split("\r\n");
    let status = lines
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| lost("no status"))?;
    let (mut length, mut keeps) = (0, true);
    for (name, value) in lines.filter_map(|line| line.split_once(':')) {
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            length = value.parse().map_err(|_| lost("no length"))?;
        }
        if name.eq_ignore_ascii_case("connection") && value.eq_ignore_ascii_case("close") {
            keeps = false;
        }
    }
    if length > MAX_BODY {
        return Err(lost("the body is too long"));
    }
    Ok(Some((status, length, keeps, end.saturating_add(4))))
}
