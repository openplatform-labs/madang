//! What happens to the records when the way to PostgreSQL breaks, at any point of a transaction.
//!
//! These need a server: `tools/postgres-tests.sh`.

use crate::shop::{Shop, builder, clock, fill, order};
use mbase::platform::now_millis;
use mbase::{Date, DateTime, Dec, Res};
use mkernel::*;
use mpg::testing::Base;
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// No limit.
pub const ALL: i64 = i64::MAX;

/// Stands between the program and the server, and breaks what goes through.
pub struct Relay {
    pub address: SocketAddr,
    pub rules: Arc<Rules>,
}

pub struct Rules {
    server: SocketAddr,
    /// So many bytes still go to the server, then the connection breaks.
    pub left: AtomicI64,
    /// The next answer doesn't arrive, and the connection breaks.
    is_deaf: AtomicBool,
    /// The next answer is nonsense.
    is_garbled: AtomicBool,
    /// Milliseconds that the next bytes to the server have to wait. The connection stays.
    delay: AtomicU64,
    is_closed: AtomicBool,
    pub sent: AtomicI64,
    open: Mutex<Vec<TcpStream>>,
}

impl Relay {
    pub fn new(server: SocketAddr) -> Relay {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let rules = Arc::new(Rules {
            server,
            left: AtomicI64::new(ALL),
            is_deaf: AtomicBool::new(false),
            is_garbled: AtomicBool::new(false),
            delay: AtomicU64::new(0),
            is_closed: AtomicBool::new(false),
            sent: AtomicI64::new(0),
            open: Mutex::new(Vec::new()),
        });
        let relay = Relay {
            address: listener.local_addr().unwrap(),
            rules: Arc::clone(&rules),
        };
        start(move || {
            for client in listener.incoming() {
                let client = client.unwrap();
                if !rules.is_closed.load(Ordering::SeqCst) {
                    rules.join(client);
                }
            }
        });
        relay
    }

    fn close(&self) {
        self.rules.is_closed.store(true, Ordering::SeqCst);
        for stream in self.rules.open.lock().unwrap().drain(..) {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    fn reopen(&self) {
        self.rules.is_closed.store(false, Ordering::SeqCst);
    }
}

impl Rules {
    fn join(self: &Arc<Rules>, client: TcpStream) {
        let Ok(server) = TcpStream::connect(self.server) else {
            return;
        };
        let mut open = self.open.lock().unwrap();
        open.push(client.try_clone().unwrap());
        open.push(server.try_clone().unwrap());
        let (rules, from, to) = (Arc::clone(self), client.try_clone(), server.try_clone());
        start(move || rules.carry(from.unwrap(), to.unwrap(), true));
        let rules = Arc::clone(self);
        start(move || rules.carry(server, client, false));
    }

    fn carry(&self, mut from: TcpStream, mut to: TcpStream, is_there: bool) {
        let mut bytes = vec![0; 16 * 1024];
        loop {
            let size = match from.read(&mut bytes) {
                Ok(0) => break,
                Ok(size) => size,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(_) => break,
            };
            let mut part = bytes[..size].to_vec();
            let mut is_last = false;
            if is_there {
                let delay = self.delay.swap(0, Ordering::SeqCst);
                thread::sleep(Duration::from_millis(delay));
                let size = i64::try_from(size).unwrap();
                self.sent.fetch_add(size, Ordering::SeqCst);
                let left = self.left.load(Ordering::SeqCst);
                if left != ALL {
                    self.left.store(left.saturating_sub(size), Ordering::SeqCst);
                    part.truncate(usize::try_from(left).unwrap());
                    is_last = left <= size;
                    if is_last {
                        self.left.store(ALL, Ordering::SeqCst);
                    }
                }
            } else if self.is_deaf.swap(false, Ordering::SeqCst) {
                break;
            } else if self.is_garbled.swap(false, Ordering::SeqCst) {
                part.iter_mut().for_each(|byte| *byte ^= 0x5a);
            }
            if to.write_all(&part).is_err() || is_last {
                break;
            }
        }
        let _ = from.shutdown(Shutdown::Both);
        let _ = to.shutdown(Shutdown::Both);
    }
}

fn start<F: FnOnce() + Send + 'static>(work: F) {
    let _ = thread::Builder::new().spawn(work);
}

struct Trial {
    base: Base,
    relay: Relay,
    shop: Shop,
    /// The orders that were said to be saved.
    saved: Vec<i64>,
}

impl Trial {
    fn new() -> Trial {
        let base = Base::new().unwrap();
        let relay = Relay::new(base.place.address);
        let place = PostgresPlace {
            address: relay.address,
            patience_secs: 3,
            ..base.place.clone()
        };
        let db = Db::open_in_postgres(place, builder().unwrap().build().unwrap(), clock());
        Trial {
            shop: fill(db.unwrap()).unwrap(),
            saved: Vec::new(),
            base,
            relay,
        }
    }

    /// Whether an order was saved. What was said of it must be true.
    fn order(&mut self) -> bool {
        let lines = [(self.shop.tea, 2), (self.shop.cup, 1), (self.shop.tea, 5)];
        let result = self.shop.order(&lines);
        self.saved.extend(&result);
        self.agrees();
        result.is_ok()
    }

    fn agrees(&mut self) {
        let sql = "select id from madang.\"shop.order\" order by id";
        let there = self.base.client.simple(sql).unwrap();
        let there: Vec<i64> = there
            .iter()
            .map(|row| row[0].as_ref().unwrap().parse().unwrap())
            .collect();
        assert_eq!(there, self.saved);
    }

    fn whole(&mut self) {
        assert!(self.order());
        let ids = self.shop.run(every_order);
        assert_eq!(ids.unwrap(), self.saved);
        self.shop.db.compare().unwrap();
    }
}

#[test]
#[ignore = "needs PostgreSQL"]
fn a_connection_that_breaks_anywhere_on_the_way_there() {
    let mut trial = Trial::new();
    let before = trial.relay.rules.sent.load(Ordering::SeqCst);
    assert!(trial.order());
    let length = trial.relay.rules.sent.load(Ordering::SeqCst) - before;
    assert!(length > 500, "{length}");
    let mut results = Vec::new();
    // The commit is at the end, so the last bytes are tried one by one.
    let points = (0..length - 40).step_by(97).chain(length - 40..=length);
    for point in points {
        trial.relay.rules.left.store(point.max(1), Ordering::SeqCst);
        results.push(trial.order());
        trial.relay.rules.left.store(ALL, Ordering::SeqCst);
    }
    assert!(!results[0]);
    assert!(results.contains(&true), "{results:?}");
    trial.whole();
}

#[test]
#[ignore = "needs PostgreSQL"]
fn an_answer_that_is_lost_or_nonsense() {
    let mut trial = Trial::new();
    for _ in 0..5 {
        trial.relay.rules.is_deaf.store(true, Ordering::SeqCst);
        assert!(trial.order(), "it was written, only nobody heard of it");
        trial.relay.rules.is_garbled.store(true, Ordering::SeqCst);
        assert!(trial.order());
    }
    trial.whole();
}

/// The transaction reaches the server when the program has long given it up.
#[test]
#[ignore = "needs PostgreSQL"]
fn a_transaction_that_comes_too_late_is_not_written() {
    let mut trial = Trial::new();
    trial.relay.rules.delay.store(5_000, Ordering::SeqCst);
    assert!(!trial.order());
    thread::sleep(Duration::from_secs(4));
    trial.agrees();
    trial.whole();
}

#[test]
#[ignore = "needs PostgreSQL"]
fn while_the_server_is_away_nothing_is_read_or_written() {
    let mut trial = Trial::new();
    assert!(trial.order());
    trial.relay.close();
    let begun = now_millis();
    assert!(!trial.order());
    // It has to look for its transaction first, and gives up after half a minute.
    assert!((29_000..45_000).contains(&(now_millis() - begun)));
    let error = trial.shop.dump().unwrap_err().to_string();
    trial.relay.reopen();
    assert!(trial.shop.dump().is_err(), "it stays stopped: {error}");
    trial.shop.is_lost = true;
}

#[test]
#[ignore = "needs PostgreSQL"]
fn a_connection_that_breaks_between_two_transactions() {
    let mut trial = Trial::new();
    trial.whole();
    trial.relay.close();
    // What was confirmed just now is still good for a moment.
    thread::sleep(Duration::from_millis(5_100));
    assert!(trial.shop.dump().is_err());
    assert!(trial.shop.order(&[(trial.shop.tea, 1)]).is_err());
    trial.relay.reopen();
    thread::sleep(Duration::from_millis(1_100));
    trial.whole();
}

fn every_order(tx: &mut Tx) -> Res<Vec<i64>> {
    let mut ids = tx.search("shop.order", Domain::All)?;
    ids.sort();
    Ok(ids)
}

fn second(base: &Base) -> Res<Db> {
    Db::open_in_postgres(base.place.clone(), builder()?.build()?, clock())
}

#[test]
#[ignore = "needs PostgreSQL"]
fn a_second_program_is_kept_out_and_one_that_was_pushed_out_writes_nothing() {
    let mut trial = Trial::new();
    trial.whole();
    assert!(second(&trial.base).is_err());
    trial.whole();

    // The first one loses its lock, and the second is there before it can come back.
    let end = "select pg_terminate_backend(pid) from pg_stat_activity \
               where application_name like 'madang %' and datname = current_database()";
    trial.base.client.simple(end).unwrap();
    let mut other = second(&trial.base).unwrap();
    assert!(!trial.order());
    assert!(!trial.order());
    drop(other.run(&Ctx::system(), |tx| {
        tx.create("shop.order", order(trial.shop.kim, &[(trial.shop.tea, 1)]))
    }));
    other.compare().unwrap();
    drop(other);
    assert!(trial.shop.dump().is_err(), "it doesn't come back");
    trial.shop.is_lost = true;
}

/// Somebody writes into the state by hand.
#[test]
#[ignore = "needs PostgreSQL"]
fn a_change_from_outside_stops_the_program() {
    let mut trial = Trial::new();
    trial.whole();
    let sql = "update madang_meta.state set commits = commits + 1";
    trial.base.client.simple(sql).unwrap();
    assert!(!trial.order());
    assert!(trial.shop.dump().is_err());
    trial.shop.is_lost = true;
}

#[test]
#[ignore = "needs PostgreSQL"]
fn what_the_server_refuses_is_taken_back() {
    let mut trial = Trial::new();
    trial.whole();
    let table = "alter table madang.\"shop.line\"";
    let sql = format!("{table} add constraint few check (quantity < 100)");
    trial.base.client.simple(&sql).unwrap();
    let before = trial.shop.dump().unwrap();
    // Once in the first batch and once far behind it.
    for count in [1, 2_000] {
        let mut lines = vec![(trial.shop.tea, 1); count];
        lines.push((trial.shop.tea, 100));
        assert!(trial.shop.order(&lines).is_err());
        assert_eq!(trial.shop.dump().unwrap(), before);
    }
    let sql = format!("{table} drop constraint few");
    trial.base.client.simple(&sql).unwrap();
    trial.whole();
}

#[test]
#[ignore = "needs PostgreSQL"]
fn a_server_that_may_forget_is_refused() {
    let mut base = Base::new().unwrap();
    let name = base.place.database.clone();
    let sql = format!("alter database {name} set synchronous_commit = off");
    base.client.simple(&sql).unwrap();
    assert!(second(&base).is_err());
    let sql = format!("alter database {name} reset synchronous_commit");
    base.client.simple(&sql).unwrap();
    drop(second(&base).unwrap());
}

#[test]
#[ignore = "needs PostgreSQL"]
fn a_start_that_fails_leaves_nothing_behind() {
    let mut base = Base::new().unwrap();
    let relay = Relay::new(base.place.address);
    let place = PostgresPlace {
        address: relay.address,
        patience_secs: 3,
        ..base.place.clone()
    };
    let open = || Db::open_in_postgres(place.clone(), builder()?.build()?, clock());
    let schemas =
        "select count(*)::text from information_schema.schemata where schema_name like 'madang%'";
    let mut failed = 0;
    for point in (700..).step_by(1_500) {
        relay.rules.left.store(point, Ordering::SeqCst);
        let result = open();
        relay.rules.left.store(ALL, Ordering::SeqCst);
        if result.is_ok() {
            break;
        }
        failed += 1;
        let count = base.client.simple(schemas).unwrap();
        // Only if the very last answer was lost, all of it is there.
        if count[0][0].as_deref() != Some("0") {
            assert_eq!(count[0][0].as_deref(), Some("3"));
            break;
        }
    }
    assert!(failed > 3, "{failed}");
    open().unwrap().compare().unwrap();
}

#[test]
#[ignore = "needs PostgreSQL"]
fn every_kind_of_value_comes_back_as_it_was() {
    let build = || {
        let mut b = builder()?;
        b.model("odd.thing", "이상한 것")
            .field("name", text("이름"))
            .field("notes", multiline("글"))
            .field("many", integer("정수"))
            .field("much", decimal("수"))
            .field("is_so", boolean("그런가"))
            .field("day", date("날"))
            .field("moment", datetime("때"))
            .field("others", many2many("다른 것", "odd.thing"))
            .done()?;
        b.build()
    };
    let base = Base::new().unwrap();
    let open = || Db::open_in_postgres(base.place.clone(), build()?, clock());
    let mut db = open().unwrap();
    let day = |text: &str| Date::parse(text).unwrap();
    let most = Dec::parse("999999999999999.999999").unwrap();
    db.run(&Ctx::system(), |tx| {
        let first = tx.create("odd.thing", vals! { "name" => "" })?;
        let last = tx.create(
            "odd.thing",
            vals! {
                "name" => "\\N \\\\ \t 끝 \u{1f600} ' \" \\.", "notes" => "하나\r\n둘\n\\.\n\u{1}\u{7f}",
                "many" => 999_999_999_999_999_i64, "much" => most, "is_so" => true, "day" => day("9999-12-31"),
                "moment" => DateTime::from_secs(253_402_214_399)?, "others" => vec![first],
            },
        )?;
        let vals = vals! {
            "name" => "\\N", "many" => -999_999_999_999_999_i64, "much" => most.neg()?, "day" => day("0001-01-01"),
            "moment" => DateTime::from_secs(-62_135_510_400)?, "others" => vec![last, first],
        };
        tx.create("odd.thing", vals).map(|_| ())
    })
    .unwrap();
    db.compare().unwrap();
    let before = db.run(&Ctx::system(), |tx| tx.dump()).unwrap();
    drop(db);
    let mut db = open().unwrap();
    assert_eq!(db.run(&Ctx::system(), |tx| tx.dump()).unwrap(), before);
}

/// `tools/postgres-tests.sh` kills the server again and again meanwhile.
#[test]
#[ignore = "somebody has to kill the server"]
fn a_server_that_is_killed() {
    let base = Base::new().unwrap();
    let mut shop = fill(second(&base).unwrap()).unwrap();
    let (mut saved, mut refused) = (Vec::new(), 0);
    let mut starts = Vec::new();
    let end = now_millis() + 20_000;
    while now_millis() < end {
        match shop.order(&[(shop.tea, 2), (shop.cup, 1)]) {
            Ok(id) => saved.push(id),
            Err(_) => refused += 1,
        }
        if (saved.len() + refused) % 50 == 0
            && let Ok(mut client) = mpg::Client::connect(&base.place)
        {
            let start = client.simple("select pg_postmaster_start_time()");
            starts.extend(start.ok());
        }
    }
    starts.dedup();
    assert!(starts.len() > 2, "nobody has killed it");
    thread::sleep(Duration::from_secs(3));
    saved.push(shop.order(&[(shop.tea, 1)]).unwrap());
    let there = shop.run(every_order).unwrap();
    assert_eq!(there, saved, "{refused} refused");
    shop.db.compare().unwrap();
    println!(
        "{} servers, {} saved, {refused} refused",
        starts.len(),
        saved.len()
    );
}
