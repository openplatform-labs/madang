use mbase::platform::{lock, log, log_line, now_millis, read, spawn_named, write};
use mbase::{Clock, DateTime, Error};
use std::io;
use std::sync::{Arc, Mutex, RwLock};

#[test]
fn a_fixed_clock_moves_only_when_set() {
    let start = DateTime::from_secs(1_000).unwrap();
    let clock = Clock::fixed(start);
    assert_eq!((clock.now(), clock.now()), (start, start));
    clock.set(start.add_secs(60).unwrap());
    assert_eq!(clock.now().secs(), 1_060);
}

#[test]
fn the_system_clock_ignores_set() {
    let clock = Clock::system();
    clock.set(DateTime::EPOCH);
    let now = now_millis() / 1000;
    assert!(now > 1_700_000_000 && (now - clock.now().secs()).abs() <= 1);
}

#[test]
fn a_log_entry_stays_on_one_line() {
    let line = log_line(DateTime::EPOCH, "error", "이름 \"a\nb\r\u{1b}[31m\"");
    assert_eq!(
        line,
        "1970-01-01T00:00:00Z error 이름 \"a\\u{a}b\\u{d}\\u{1b}[31m\"\n"
    );
    log("info", "a test wrote this");
}

#[test]
fn threads_share_locks() {
    let shared = Arc::new((Mutex::new(0), RwLock::new(0)));
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let shared = Arc::clone(&shared);
            spawn_named("adder", 256 * 1024, move || {
                *lock(&shared.0) += 1;
                *write(&shared.1) += 1;
            })
            .unwrap()
        })
        .collect();
    for handle in handles {
        let _ = handle.join();
    }
    assert_eq!((*lock(&shared.0), *read(&shared.1)), (4, 4));
}

#[test]
fn users_see_only_what_is_meant_for_them() {
    assert_eq!(
        Error::Invalid("수량을 입력하십시오.".to_string()).user_message(),
        "수량을 입력하십시오."
    );
    let storage = Error::from(io::Error::other("/secret/path"));
    assert!(matches!(&storage, Error::Storage(detail) if detail == "/secret/path"));
    assert!(
        storage.to_string().contains("/secret/path") && !storage.user_message().contains("secret")
    );
    let bug = Error::Bug("field x".to_string());
    assert!(bug.to_string().contains("field x") && !bug.user_message().contains("field x"));
}
