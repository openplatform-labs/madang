use crate::head::Reject;
use crate::inbox::{Arrived, Inbox, Rules, Step};
use crate::response::Response;
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Shutdown, TcpStream};
use std::sync::Arc;

/// So that one connection that sends without end can't keep the others waiting.
const READS_PER_TURN: usize = 4;
/// How long the client may take to read the last answer and close.
const DRAIN_MS: u64 = 2_000;

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub idle_ms: u64,
    pub request_ms: u64,
    pub write_ms: u64,
}

/// The request that a worker has.
#[derive(Debug)]
pub struct Exchange {
    pub method: &'static str,
    pub path: String,
    pub is_head: bool,
    pub keeps: bool,
    pub started: u64,
}

#[derive(Debug)]
enum Phase {
    Reading,
    Working(Exchange),
    Writing(Outgoing),
    /// We have finished. Closing while the client still sends would throw away the answer it has not read yet.
    Draining,
}

#[derive(Debug)]
struct Outgoing {
    head: Vec<u8>,
    shared: Option<Arc<Vec<u8>>>,
    sent: usize,
    keeps: bool,
}

pub enum Event {
    Nothing,
    /// Bytes moved, so there may be more to do right away.
    Progress,
    Arrived(Box<Arrived>),
    Refused(Reject),
    Gone,
}

enum Received {
    Bytes(usize),
    Nothing,
    End,
}

/// What goes on every answer.
pub struct Seal<'a> {
    pub date: &'a str,
    /// See `Config::fetches`.
    pub fetches: &'a str,
}

/// One client. The socket never blocks, so `turn` returns at once.
#[derive(Debug)]
pub struct Conn {
    stream: TcpStream,
    pub peer: IpAddr,
    inbox: Inbox,
    phase: Phase,
    /// When the phase began.
    since: u64,
    /// When the first byte of the request that is being read came.
    first_byte: Option<u64>,
}

impl Conn {
    pub fn new(stream: TcpStream, peer: IpAddr, now: u64) -> std::io::Result<Conn> {
        stream.set_nonblocking(true)?;
        stream.set_nodelay(true)?;
        Ok(Conn {
            stream,
            peer,
            inbox: Inbox::default(),
            phase: Phase::Reading,
            since: now,
            first_byte: None,
        })
    }

    pub fn is_reading(&self) -> bool {
        matches!(self.phase, Phase::Reading)
    }

    /// Since when the client has been the one to wait for. `None` while a worker has its request.
    pub fn waiting_since(&self) -> Option<u64> {
        match self.phase {
            Phase::Working(_) => None,
            _ => Some(self.since),
        }
    }

    pub fn work(&mut self, exchange: Exchange) {
        self.phase = Phase::Working(exchange);
    }

    pub fn end_work(&mut self) -> Option<Exchange> {
        match std::mem::replace(&mut self.phase, Phase::Draining) {
            Phase::Working(exchange) => Some(exchange),
            other => {
                self.phase = other;
                None
            }
        }
    }

    pub fn reply(
        &mut self,
        response: Response,
        is_head: bool,
        keeps: bool,
        seal: &Seal<'_>,
        now: u64,
    ) {
        let (head, shared) = response.into_wire(seal.date, keeps, is_head, seal.fetches);
        self.since = now;
        self.phase = Phase::Writing(Outgoing {
            head,
            shared,
            sent: 0,
            keeps,
        });
    }

    pub fn turn(&mut self, rules: &Rules, limits: &Limits, now: u64, chunk: &mut [u8]) -> Event {
        match self.phase {
            Phase::Reading => self.read(rules, limits, now, chunk),
            Phase::Working(_) => Event::Nothing,
            Phase::Writing(_) => self.write(limits, now),
            Phase::Draining => self.drain(now, chunk),
        }
    }

    fn read(&mut self, rules: &Rules, limits: &Limits, now: u64, chunk: &mut [u8]) -> Event {
        // Requests that are already here come first. If we read on, a client could fill the memory with them.
        if let Some(event) = self.next_request(rules) {
            return event;
        }
        let mut is_new = false;
        for _ in 0..READS_PER_TURN {
            match receive(&self.stream, chunk) {
                Received::Bytes(count) => {
                    self.inbox.push(chunk.get(..count).unwrap_or(&[]));
                    is_new = true;
                }
                Received::Nothing => break,
                Received::End if is_new => break,
                Received::End => return Event::Gone,
            }
        }
        if is_new && let Some(event) = self.next_request(rules) {
            return event;
        }
        if self.first_byte.is_none() && !self.inbox.is_empty() {
            self.first_byte = Some(now);
        }
        match self.first_byte {
            Some(first) if now.saturating_sub(first) > limits.request_ms => {
                Event::Refused(Reject::new(408, "slow request"))
            }
            None if now.saturating_sub(self.since) > limits.idle_ms => Event::Gone,
            _ if is_new => Event::Progress,
            _ => Event::Nothing,
        }
    }

    fn next_request(&mut self, rules: &Rules) -> Option<Event> {
        match self.inbox.take_request(rules) {
            Step::More => None,
            Step::Ready(arrived) => Some(Event::Arrived(arrived)),
            Step::Refused(reject) => Some(Event::Refused(reject)),
        }
    }

    fn write(&mut self, limits: &Limits, now: u64) -> Event {
        let Phase::Writing(out) = &mut self.phase else {
            return Event::Nothing;
        };
        let mut has_moved = false;
        while let Some(rest) = out.rest() {
            match (&self.stream).write(rest) {
                Ok(0) => return Event::Gone,
                Ok(count) => {
                    out.sent = out.sent.saturating_add(count);
                    has_moved = true;
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) if is_not_ready(error.kind()) => {
                    return if now.saturating_sub(self.since) > limits.write_ms {
                        Event::Gone
                    } else if has_moved {
                        Event::Progress
                    } else {
                        Event::Nothing
                    };
                }
                Err(_) => return Event::Gone,
            }
        }
        if out.keeps {
            self.phase = Phase::Reading;
        } else if self.stream.shutdown(Shutdown::Write).is_ok() {
            self.phase = Phase::Draining;
        } else {
            return Event::Gone;
        }
        self.since = now;
        self.first_byte = None;
        Event::Progress
    }

    fn drain(&mut self, now: u64, chunk: &mut [u8]) -> Event {
        for _ in 0..READS_PER_TURN {
            match receive(&self.stream, chunk) {
                Received::Bytes(_) => {}
                Received::Nothing => break,
                Received::End => return Event::Gone,
            }
        }
        if now.saturating_sub(self.since) > DRAIN_MS {
            Event::Gone
        } else {
            Event::Nothing
        }
    }
}

impl Outgoing {
    /// What has not been sent of the part that is being sent. `None` once all is sent.
    fn rest(&self) -> Option<&[u8]> {
        let rest = match self.sent.checked_sub(self.head.len()) {
            None => self.head.get(self.sent..),
            Some(sent) => self.shared.as_ref().and_then(|body| body.get(sent..)),
        };
        rest.filter(|rest| !rest.is_empty())
    }
}

/// A broken connection counts as ended.
fn receive(mut stream: &TcpStream, chunk: &mut [u8]) -> Received {
    loop {
        match stream.read(chunk) {
            Ok(0) => return Received::End,
            Ok(count) => return Received::Bytes(count),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) if is_not_ready(error.kind()) => return Received::Nothing,
            Err(_) => return Received::End,
        }
    }
}

fn is_not_ready(kind: ErrorKind) -> bool {
    matches!(kind, ErrorKind::WouldBlock | ErrorKind::TimedOut)
}
