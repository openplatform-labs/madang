use crate::access::AccessLog;
use crate::assets::Assets;
use crate::conn::Limits;
use crate::front::{Front, State};
use crate::inbox::Rules;
use crate::request::Request;
use crate::response::Response;
use crate::stop::StopFlag;
use crate::workers;
use mbase::platform::log;
use mbase::{Error, Res};
use std::net::{IpAddr, SocketAddr, TcpListener};
use std::sync::mpsc::channel;

/// The application. It runs on several threads at once, and a panic in it ends the process.
pub type Handler = Box<dyn Fn(Request) -> Response + Send + Sync>;

pub struct Config {
    pub bind: SocketAddr,
    /// The names in `Host` that are ours, without a port. An IPv6 address needs its brackets.
    pub hosts: Vec<String>,
    /// Threads that run the application.
    pub workers: usize,
    /// Complete requests that may wait for a worker. Beyond that the answer is 503.
    pub queue: usize,
    /// Open connections. Beyond that the client that has most of them loses one.
    pub connections: usize,
    pub body_bytes: usize,
    /// Between two requests.
    pub idle_ms: u64,
    /// From the first byte of a request to its last.
    pub request_ms: u64,
    /// For a whole answer.
    pub write_ms: u64,
    /// The one other origin that the pages may read from, or nothing. ARCHITECTURE.md section 8 has the reasons.
    pub fetches: String,
    /// Gets the access log line by line, on a thread of its own.
    pub access_log: Box<dyn Fn(&str) + Send>,
}

impl Config {
    pub fn new(bind: SocketAddr) -> Config {
        Config {
            bind,
            hosts: own_names(bind.ip()),
            workers: 8,
            queue: 64,
            // macOS allows 256 descriptors by default.
            connections: 192,
            body_bytes: 1024 * 1024,
            idle_ms: 60_000,
            request_ms: 20_000,
            write_ms: 60_000,
            fetches: String::new(),
            access_log: Box::new(|line: &str| log("access", line)),
        }
    }
}

/// The loopback names, and the address itself if it is one that a client can use.
fn own_names(ip: IpAddr) -> Vec<String> {
    let mut names = vec![
        "localhost".to_string(),
        "127.0.0.1".to_string(),
        "[::1]".to_string(),
    ];
    if !ip.is_unspecified() && !ip.is_loopback() {
        names.push(match ip {
            IpAddr::V4(ip) => ip.to_string(),
            IpAddr::V6(ip) => format!("[{ip}]"),
        });
    }
    names
}

pub struct Server {
    config: Config,
    assets: Assets,
    listener: TcpListener,
    address: SocketAddr,
}

impl Server {
    /// From here on clients can connect, and they wait until `run`.
    pub fn bind(config: Config, assets: Assets) -> Res<Server> {
        let bind = config.bind;
        let failed = |error: std::io::Error| Error::Storage(format!("listen on {bind}: {error}"));
        let listener = TcpListener::bind(bind).map_err(failed)?;
        listener.set_nonblocking(true).map_err(failed)?;
        let address = listener.local_addr().map_err(failed)?;
        Ok(Server {
            config,
            assets,
            listener,
            address,
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// Serves until `stop`, then answers what is running and returns. `handler` is dropped by then.
    pub fn run(self, handler: Handler, stop: &StopFlag) -> Res<()> {
        let config = self.config;
        let (jobs, waiting_jobs) = channel();
        let (finished, done) = channel();
        let max_jobs = config.workers.max(1).saturating_add(config.queue);
        let threads = workers::start(config.workers, handler, waiting_jobs, &finished)?;
        let front = Front {
            listener: Some(self.listener),
            assets: self.assets,
            rules: Rules {
                hosts: config.hosts,
                body_bytes: config.body_bytes,
            },
            limits: Limits {
                idle_ms: config.idle_ms,
                request_ms: config.request_ms,
                write_ms: config.write_ms,
            },
            fetches: config.fetches,
            max_connections: config.connections.max(1),
            max_jobs,
            // A quarter stays free for others, or one busy client could have everyone else refused.
            max_jobs_each: max_jobs.saturating_sub(max_jobs / 4),
            jobs,
            done,
            log: AccessLog::start(config.access_log)?,
            state: State::default(),
        };
        if !front.run(stop) {
            // Waiting for them could take forever. They end with the process.
            return Err(Error::Bug(
                "requests were still running at the end".to_string(),
            ));
        }
        for thread in threads {
            let _ = thread.join();
        }
        Ok(())
    }
}
