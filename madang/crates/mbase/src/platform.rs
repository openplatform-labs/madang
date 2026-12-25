//! The few places where rustc and Rattle could differ, and the only ones that read the clock or write to stderr.

use crate::datetime::DateTime;
use std::io::{self, Write};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

/// In both, `lock` gives a `Result`. In Rattle's dialect it is never `Err`.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn read<T>(lock: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(PoisonError::into_inner)
}

pub fn write<T>(lock: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    lock.write().unwrap_or_else(PoisonError::into_inner)
}

pub fn spawn_named<F>(name: &str, stack_bytes: usize, work: F) -> io::Result<thread::JoinHandle<()>>
where
    F: FnOnce() + Send + 'static,
{
    thread::Builder::new()
        .name(name.to_string())
        .stack_size(stack_bytes)
        .spawn(work)
}

/// Milliseconds since 1970, or 0 if the clock is before it. It jumps if someone sets the system clock.
pub fn now_millis() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(elapsed) => i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX),
        Err(_) => 0,
    }
}

/// The system's time, or a time that a test sets and moves.
#[derive(Debug)]
pub struct Clock {
    fixed: Option<AtomicI64>,
}

impl Clock {
    pub fn system() -> Clock {
        Clock { fixed: None }
    }

    pub fn fixed(at: DateTime) -> Clock {
        Clock {
            fixed: Some(AtomicI64::new(at.secs())),
        }
    }

    pub fn now(&self) -> DateTime {
        let secs = match &self.fixed {
            Some(fixed) => fixed.load(Ordering::SeqCst),
            None => now_millis() / 1000,
        };
        DateTime::from_secs(secs).unwrap_or(DateTime::EPOCH)
    }

    /// Moves a fixed clock. A system clock ignores it.
    pub fn set(&self, at: DateTime) {
        if let Some(fixed) = &self.fixed {
            fixed.store(at.secs(), Ordering::SeqCst);
        }
    }
}

/// One line on stderr: the time, `level` and `message`. A closed stderr is ignored.
pub fn log(level: &str, message: &str) {
    let line = log_line(Clock::system().now(), level, message);
    let _ = io::stderr().write_all(line.as_bytes());
}

/// Control characters are escaped, so text from a user can't forge another line.
pub fn log_line(at: DateTime, level: &str, message: &str) -> String {
    let mut line = format!("{at} {level} ");
    for character in message.chars() {
        if character.is_control() {
            line.push_str(&format!("\\u{{{:x}}}", u32::from(character)));
        } else {
            line.push(character);
        }
    }
    line.push('\n');
    line
}
