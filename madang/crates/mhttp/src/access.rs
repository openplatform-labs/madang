use mbase::Res;
use mbase::platform::spawn_named;
use std::sync::mpsc::{Receiver, SyncSender, channel, sync_channel};
use std::time::Duration;

const MAX_WAITING: usize = 1024;
/// How long the last lines may take. If nobody reads stderr any more, they would take forever.
const FINISH_TIME: Duration = Duration::from_secs(2);

/// One line per answer, written by a thread of its own so that a slow stderr can't hold up the server.
/// If too many wait, new lines are dropped.
pub struct AccessLog {
    lines: SyncSender<String>,
    ended: Receiver<()>,
}

/// What a line may say. Addresses, queries, header fields and bodies never get here.
pub struct Entry<'a> {
    pub method: &'static str,
    pub path: &'a str,
    pub status: u16,
    pub bytes: usize,
    pub millis: u64,
}

impl AccessLog {
    pub fn start(write: Box<dyn Fn(&str) + Send>) -> Res<AccessLog> {
        let (lines, waiting) = sync_channel::<String>(MAX_WAITING);
        let (end, ended) = channel();
        spawn_named("access-log", 256 * 1024, move || {
            while let Ok(line) = waiting.recv() {
                write(&line);
            }
            drop(write);
            let _ = end.send(());
        })?;
        Ok(AccessLog { lines, ended })
    }

    pub fn answered(&self, entry: &Entry<'_>) {
        // An unknown path is whatever someone typed, so it stays out.
        let path = if entry.status == 404 { "-" } else { entry.path };
        self.add(format!(
            "{} {path} {} {}B {}ms",
            entry.method, entry.status, entry.bytes, entry.millis
        ));
    }

    pub fn refused(&self, status: u16, why: &str) {
        self.add(format!("- - {status} {why}"));
    }

    fn add(&self, line: String) {
        let _ = self.lines.try_send(line);
    }

    /// Waits until the lines that are left are written.
    pub fn finish(self) {
        drop(self.lines);
        let _ = self.ended.recv_timeout(FINISH_TIME);
    }
}
