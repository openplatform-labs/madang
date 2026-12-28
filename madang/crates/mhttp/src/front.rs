use crate::access::{AccessLog, Entry};
use crate::assets::Assets;
use crate::conn::{Conn, Event, Exchange, Limits, Seal};
use crate::date::http_date;
use crate::head::Reject;
use crate::inbox::{Arrived, Rules};
use crate::places::{Running, Waiting, who_leaves};
use crate::response::{Response, refusal};
use crate::steady::Steady;
use crate::stop::StopFlag;
use crate::workers::{Done, Job};
use mbase::Clock;
use mbase::platform::{log, now_millis};
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::net::{IpAddr, TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

const CHUNK: usize = 16 * 1024;
const ACCEPTS_PER_TURN: usize = 64;
/// How long running requests may take once the server stops.
const GRACE_MS: u64 = 10_000;
const COMPLAIN_EVERY_MS: u64 = 10_000;

/// The one thread that touches sockets. It goes round all connections without ever waiting for one, so a slow client costs
/// a place in the table but no worker.
pub struct Front {
    pub listener: Option<TcpListener>,
    pub assets: Assets,
    pub rules: Rules,
    pub limits: Limits,
    /// See `Config::fetches`.
    pub fetches: String,
    pub max_connections: usize,
    /// Requests that may run or wait for a worker.
    pub max_jobs: usize,
    /// How many of them may be of one client.
    pub max_jobs_each: usize,
    pub jobs: Sender<Job>,
    pub done: Receiver<Done>,
    pub log: AccessLog,
    pub state: State,
}

#[derive(Default)]
pub struct State {
    conns: BTreeMap<u64, Conn>,
    last_id: u64,
    running: Running,
    now: u64,
    is_busy: bool,
    is_stopping: bool,
    complained: Option<u64>,
}

impl Front {
    /// Returns after `stop`. Gives false if the application still had requests when the grace period ended.
    pub fn run(mut self, stop: &StopFlag) -> bool {
        let mut steady = Steady::new(now_millis());
        let mut chunk = vec![0u8; CHUNK];
        let mut last_busy = 0;
        let mut stopped_at = None;
        loop {
            self.state.now = steady.advance(now_millis());
            let now = self.state.now;
            if stopped_at.is_none() && stop.is_stopped() {
                stopped_at = Some(now);
                self.state.is_stopping = true;
                self.listener = None;
            }
            self.accept();
            self.turn_all(&mut chunk);
            if let Some(since) = stopped_at
                && (self.state.conns.is_empty() || now.saturating_sub(since) > GRACE_MS)
            {
                break;
            }
            if self.state.is_busy {
                last_busy = now;
            }
            self.wait(pause(self.state.is_busy, now.saturating_sub(last_busy)));
        }
        self.log.finish();
        self.state.running.total() == 0
    }

    fn accept(&mut self) {
        for _ in 0..ACCEPTS_PER_TURN {
            let is_full = self.state.conns.len() >= self.max_connections;
            let victim = if is_full { self.leaver() } else { None };
            if is_full && victim.is_none() {
                return;
            }
            let Some(listener) = &self.listener else {
                return;
            };
            match listener.accept() {
                Ok((stream, address)) => {
                    if let Some(id) = victim {
                        self.state.conns.remove(&id);
                    }
                    self.admit(stream, address.ip());
                }
                Err(error) => match error.kind() {
                    ErrorKind::WouldBlock => return,
                    ErrorKind::Interrupted
                    | ErrorKind::ConnectionAborted
                    | ErrorKind::ConnectionReset => {}
                    _ => {
                        // Most likely we are out of descriptors, and one less connection gives one back.
                        self.complain(&format!("accept: {error}"));
                        if let Some(id) = self.leaver() {
                            self.state.conns.remove(&id);
                        }
                        return;
                    }
                },
            }
        }
    }

    fn admit(&mut self, stream: TcpStream, peer: IpAddr) {
        // A client that is already gone makes this fail.
        if let Ok(conn) = Conn::new(stream, peer, self.state.now) {
            self.state.last_id = self.state.last_id.saturating_add(1);
            self.state.conns.insert(self.state.last_id, conn);
            self.state.is_busy = true;
        }
    }

    /// An idle client connects again when it needs to. A request that a worker has is never cut off.
    fn leaver(&self) -> Option<u64> {
        let waiting: Vec<Waiting> = self
            .state
            .conns
            .iter()
            .filter_map(|(id, conn)| {
                conn.waiting_since().map(|since| Waiting {
                    id: *id,
                    since,
                    peer: conn.peer,
                })
            })
            .collect();
        who_leaves(&waiting)
    }

    fn turn_all(&mut self, chunk: &mut [u8]) {
        let mut conns = std::mem::take(&mut self.state.conns);
        conns.retain(|id: &u64, conn: &mut Conn| self.turn(*id, conn, chunk));
        self.state.conns = conns;
    }

    /// Gives false if the connection is over.
    fn turn(&mut self, id: u64, conn: &mut Conn, chunk: &mut [u8]) -> bool {
        if self.state.is_stopping && conn.is_reading() {
            return false;
        }
        match conn.turn(&self.rules, &self.limits, self.state.now, chunk) {
            Event::Nothing => return true,
            Event::Gone => return false,
            Event::Progress => {}
            Event::Arrived(arrived) => self.dispatch(id, conn, *arrived),
            Event::Refused(reject) => self.refuse(conn, reject),
        }
        self.state.is_busy = true;
        true
    }

    fn dispatch(&mut self, id: u64, conn: &mut Conn, arrived: Arrived) {
        let mut request = arrived.request;
        request.peer = conn.peer;
        let exchange = Exchange {
            method: if arrived.is_head {
                "HEAD"
            } else {
                request.method.name()
            },
            path: request.path.clone(),
            is_head: arrived.is_head,
            keeps: arrived.keeps,
            started: self.state.now,
        };
        if let Some(response) = self.assets.respond(&request) {
            self.answer(conn, &exchange, response);
        } else if self.state.running.total() >= self.max_jobs
            || self.state.running.of(conn.peer) >= self.max_jobs_each
        {
            self.refuse(conn, Reject::new(503, "busy"));
        } else if self.jobs.send(Job { conn: id, request }).is_ok() {
            self.state.running.add(conn.peer);
            conn.work(exchange);
        } else {
            self.refuse(conn, Reject::new(503, "no workers"));
        }
    }

    fn refuse(&mut self, conn: &mut Conn, reject: Reject) {
        self.log.refused(reject.status, reject.why);
        let seal = Seal {
            date: &date(),
            fetches: &self.fetches,
        };
        conn.reply(refusal(reject), false, false, &seal, self.state.now);
    }

    fn answer(&mut self, conn: &mut Conn, exchange: &Exchange, response: Response) {
        self.log.answered(&Entry {
            method: exchange.method,
            path: &exchange.path,
            status: response.status(),
            bytes: if exchange.is_head {
                0
            } else {
                response.body().len()
            },
            millis: self.state.now.saturating_sub(exchange.started),
        });
        let keeps = exchange.keeps && !self.state.is_stopping;
        let seal = Seal {
            date: &date(),
            fetches: &self.fetches,
        };
        conn.reply(response, exchange.is_head, keeps, &seal, self.state.now);
    }

    /// Sleeps for `millis`, but not past the next answer of a worker.
    fn wait(&mut self, millis: u64) {
        self.state.is_busy = false;
        let mut next = if millis == 0 {
            self.done.try_recv().ok()
        } else {
            self.done.recv_timeout(Duration::from_millis(millis)).ok()
        };
        while let Some(done) = next {
            self.finish(done);
            next = self.done.try_recv().ok();
        }
    }

    fn finish(&mut self, done: Done) {
        self.state.running.remove(done.peer);
        self.state.is_busy = true;
        let Some(mut conn) = self.state.conns.remove(&done.conn) else {
            return;
        };
        if let Some(exchange) = conn.end_work() {
            self.answer(&mut conn, &exchange, done.response);
        }
        self.state.conns.insert(done.conn, conn);
    }

    fn complain(&mut self, text: &str) {
        let now = self.state.now;
        let is_due = self
            .state
            .complained
            .is_none_or(|last| now.saturating_sub(last) > COMPLAIN_EVERY_MS);
        if is_due {
            self.state.complained = Some(now);
            log("warn", text);
        }
    }
}

/// std has no way to wait for many sockets, so the thread looks again and again: often while there is work, then less.
fn pause(is_busy: bool, quiet_ms: u64) -> u64 {
    match quiet_ms {
        _ if is_busy => 0,
        0..200 => 1,
        200..5_000 => 5,
        _ => 20,
    }
}

fn date() -> String {
    http_date(Clock::system().now())
}
