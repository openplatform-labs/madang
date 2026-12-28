//! The server over real sockets, with clients that behave and clients that don't.

use mbase::platform::{lock, now_millis, spawn_named};
use mhttp::{Assets, Config, Method, Request, Response, Server, StopFlag};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{JoinHandle, sleep};
use std::time::Duration;

const BIG: usize = 16 * 1024 * 1024;

/// What the test application shares with its test.
#[derive(Default)]
struct App {
    inside: AtomicUsize,
    is_open: AtomicBool,
    log: Mutex<Vec<String>>,
}

impl App {
    fn respond(&self, request: &Request) -> Response {
        match (request.method, request.path.as_str()) {
            (Method::Post, "/echo") => {
                Response::json(200, String::from_utf8_lossy(&request.body).to_string())
            }
            (Method::Get, "/gate") => {
                self.inside.fetch_add(1, Ordering::SeqCst);
                while !self.is_open.load(Ordering::SeqCst) {
                    sleep(Duration::from_millis(2));
                }
                Response::text(200, "through")
            }
            (Method::Get, "/big") => Response::new(200, "text/plain", vec![b'x'; BIG]),
            (Method::Get, "/evil") => {
                Response::text(200, "a").header("X-Note", "a\r\nSet-Cookie: b=c\r\n\r\n한<p>")
            }
            (Method::Get, "/odd") => Response::text(101, "a"),
            (Method::Get, "/empty") => Response::text(204, "not sent"),
            _ => Response::text(404, "없는 주소입니다."),
        }
    }

    #[cfg(test)]
    fn wait_inside(&self, count: usize) {
        for _ in 0..2_000 {
            if self.inside.load(Ordering::SeqCst) >= count {
                return;
            }
            sleep(Duration::from_millis(2));
        }
        panic!("the requests never reached the application");
    }
}

struct Running {
    address: SocketAddr,
    app: Arc<App>,
    stop: StopFlag,
    thread: Option<JoinHandle<()>>,
    is_clean: Arc<AtomicBool>,
}

impl Running {
    /// Stops the server and gives the milliseconds that took.
    fn finish(&mut self) -> i64 {
        let start = now_millis();
        self.stop.stop();
        if let Some(thread) = self.thread.take() {
            assert!(thread.join().is_ok());
        }
        now_millis().saturating_sub(start)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.stop();
    }
}

#[cfg(test)]
fn start(change: fn(&mut Config)) -> Running {
    let app = Arc::new(App::default());
    let mut config = Config::new(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)));
    config.workers = 2;
    config.queue = 8;
    config.connections = 32;
    let for_log = Arc::clone(&app);
    config.access_log = Box::new(move |line| lock(&for_log.log).push(line.to_string()));
    change(&mut config);
    let server = Server::bind(config, Assets::none()).unwrap();
    let address = server.address();
    let stop = StopFlag::new();
    let is_clean = Arc::new(AtomicBool::new(false));
    let (handler_app, flag, clean) = (Arc::clone(&app), stop.clone(), Arc::clone(&is_clean));
    let thread = spawn_named("server", 1024 * 1024, move || {
        let handler = Box::new(move |request: Request| handler_app.respond(&request));
        clean.store(server.run(handler, &flag).is_ok(), Ordering::SeqCst);
    })
    .unwrap();
    Running {
        address,
        app,
        stop,
        thread: Some(thread),
        is_clean,
    }
}

#[cfg(test)]
fn connect(running: &Running) -> TcpStream {
    let stream = TcpStream::connect(running.address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    stream
}

struct Answer {
    status: u16,
    head: String,
    body: Vec<u8>,
}

/// `None` if the connection ended or broke instead.
fn read_answer<R: BufRead>(reader: &mut R, has_body: bool) -> Option<Answer> {
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        if reader.read_line(&mut head).ok()? == 0 {
            return None;
        }
    }
    assert!(head.starts_with("HTTP/1.1 "), "bytes between two answers");
    let status = head.split(' ').nth(1)?.parse().ok()?;
    let length = head
        .lines()
        .find_map(|line| line.strip_prefix("Content-Length: "))
        .and_then(|text| text.parse().ok())
        .unwrap_or(0);
    let mut body = vec![0; if has_body { length } else { 0 }];
    reader.read_exact(&mut body).ok()?;
    Some(Answer { status, head, body })
}

fn get(path: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n")
}

fn echo(body: &str) -> String {
    let length = body.len();
    format!(
        "POST /echo HTTP/1.1\r\nHost: localhost\r\nX-Madang: 1\r\nContent-Type: application/json\r\nContent-Length: {length}\r\n\r\n{body}"
    )
}

/// One request on a connection of its own.
#[cfg(test)]
fn ask(running: &Running, text: &str) -> Option<Answer> {
    let mut stream = connect(running);
    stream.write_all(text.as_bytes()).ok()?;
    read_answer(&mut BufReader::new(stream), true)
}

#[cfg(test)]
fn assert_alive(running: &Running) {
    let answer = ask(running, &echo("{\"ok\":1}")).unwrap();
    assert_eq!(
        (answer.status, answer.body.as_slice()),
        (200, b"{\"ok\":1}".as_slice())
    );
}

// ---- clients that behave

#[test]
fn one_connection_carries_many_requests() {
    let running = start(|_| {});
    let mut stream = connect(&running);
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    for number in 0..20 {
        let body = format!("[{number}]");
        stream.write_all(echo(&body).as_bytes()).unwrap();
        let answer = read_answer(&mut reader, true).unwrap();
        assert_eq!((answer.status, answer.body), (200, body.into_bytes()));
        assert!(!answer.head.contains("Connection: close"));
    }
}

#[test]
fn requests_sent_at_once_are_answered_in_order() {
    let running = start(|_| {});
    let mut stream = connect(&running);
    let all: String = (0..200)
        .map(|number| echo(&format!("[{number}]")))
        .collect();
    stream.write_all(all.as_bytes()).unwrap();
    stream
        .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .unwrap();
    stream.write_all(get("/never").as_bytes()).unwrap();
    let mut reader = BufReader::new(stream);
    for number in 0..200 {
        let answer = read_answer(&mut reader, true).unwrap();
        assert_eq!(answer.body, format!("[{number}]").into_bytes());
    }
    let last = read_answer(&mut reader, true).unwrap();
    assert!(last.status == 404 && last.head.contains("Connection: close"));
    assert!(
        read_answer(&mut reader, true).is_none(),
        "nothing after a close"
    );
}

#[test]
fn a_client_may_finish_sending_before_it_reads() {
    let running = start(|_| {});
    let mut stream = connect(&running);
    stream.write_all(echo("[1]").as_bytes()).unwrap();
    stream.shutdown(Shutdown::Write).unwrap();
    let mut all = String::new();
    stream.read_to_string(&mut all).unwrap();
    assert!(all.ends_with("\r\n\r\n[1]"), "{all}");
}

#[test]
fn a_large_answer_arrives_whole() {
    let running = start(|_| {});
    let answer = ask(&running, &get("/big")).unwrap();
    assert!(answer.body.len() == BIG && answer.body.iter().all(|byte| *byte == b'x'));
}

#[test]
fn a_large_body_arrives_whole() {
    let running = start(|_| {});
    let body = format!("\"{}\"", "가나다".repeat(100_000));
    assert_eq!(ask(&running, &echo(&body)).unwrap().body, body.into_bytes());
}

#[test]
fn every_answer_has_the_security_headers() {
    let running = start(|_| {});
    let foreign = "GET / HTTP/1.1\r\nHost: evil.example\r\n\r\n";
    for (text, status) in [
        (get("/none").as_str(), 404),
        (echo("1").as_str(), 200),
        (foreign, 421),
        ("bad\r\n\r\n", 400),
    ] {
        let answer = ask(&running, text).unwrap();
        assert_eq!(answer.status, status);
        for field in [
            "\r\nContent-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; font-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'\r\n",
            "\r\nX-Content-Type-Options: nosniff\r\n",
            "\r\nCache-Control: no-store\r\n",
            " GMT\r\n",
        ] {
            assert!(answer.head.contains(field), "{field:?} in {}", answer.head);
        }
    }
}

#[test]
fn only_a_server_that_says_so_lets_its_pages_read_elsewhere() {
    let running = start(|config| config.fetches = "https://files.example".to_string());
    let answer = ask(&running, &get("/none")).unwrap();
    let wanted = "; connect-src 'self' https://files.example; img-src 'self' data:; ";
    assert!(answer.head.contains(wanted), "{}", answer.head);
}

#[test]
fn the_application_can_not_break_the_framing() {
    let running = start(|_| {});
    let answer = ask(&running, &get("/evil")).unwrap();
    assert!(
        answer.head.contains("\r\nX-Note: aSet-Cookie: b=c<p>\r\n"),
        "{}",
        answer.head
    );
    assert_eq!(ask(&running, &get("/odd")).unwrap().status, 500);

    let mut stream = connect(&running);
    let head = get("/big").replacen("GET", "HEAD", 1);
    stream
        .write_all(format!("{head}{}{}", get("/empty"), echo("7")).as_bytes())
        .unwrap();
    let mut reader = BufReader::new(stream);
    let big = read_answer(&mut reader, false).unwrap();
    assert!(big.head.contains(&format!("Content-Length: {BIG}\r\n")));
    let empty = read_answer(&mut reader, true).unwrap();
    assert!(empty.status == 204 && !empty.head.contains("Content-Length"));
    assert_eq!(read_answer(&mut reader, true).unwrap().body, b"7");
}

#[test]
fn many_clients_at_once_all_get_their_answers() {
    let running = Arc::new(start(|config| config.queue = 64));
    let good = Arc::new(AtomicUsize::new(0));
    let clients: Vec<_> = (0..16)
        .map(|client| {
            let (running, good) = (Arc::clone(&running), Arc::clone(&good));
            spawn_named("client", 256 * 1024, move || {
                for connection in 0..10 {
                    let mut stream = connect(&running);
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    for round in 0..6 {
                        let body = format!("[{client},{connection},{round}]");
                        stream.write_all(echo(&body).as_bytes()).unwrap();
                        let answer = read_answer(&mut reader, true).unwrap();
                        if (answer.status, answer.body) == (200, body.into_bytes()) {
                            good.fetch_add(1, Ordering::SeqCst);
                        }
                    }
                }
            })
            .unwrap()
        })
        .collect();
    for client in clients {
        assert!(client.join().is_ok());
    }
    assert_eq!(good.load(Ordering::SeqCst), 16 * 60);
}

// ---- limits

#[test]
fn a_full_queue_answers_503_and_recovers() {
    let running = start(|config| (config.workers, config.queue) = (1, 2));
    let mut held = Vec::new();
    for _ in 0..3 {
        let mut stream = connect(&running);
        stream.write_all(get("/gate").as_bytes()).unwrap();
        held.push(BufReader::new(stream));
    }
    running.app.wait_inside(1);
    sleep(Duration::from_millis(100));
    let refused = ask(&running, &echo("1")).unwrap();
    assert_eq!(refused.status, 503);
    assert!(refused.head.contains("\r\nRetry-After: 1\r\n"));
    running.app.is_open.store(true, Ordering::SeqCst);
    for reader in &mut held {
        assert_eq!(read_answer(reader, true).unwrap().body, b"through");
    }
    assert_alive(&running);
}

#[test]
fn one_client_can_not_take_the_last_places_in_the_queue() {
    let running = start(|config| (config.workers, config.queue) = (1, 7));
    let mut held = Vec::new();
    for _ in 0..6 {
        let mut stream = connect(&running);
        stream.write_all(get("/gate").as_bytes()).unwrap();
        held.push(BufReader::new(stream));
    }
    running.app.wait_inside(1);
    sleep(Duration::from_millis(100));
    // 2 of the 8 places stay free for others.
    let mut seventh = connect(&running);
    seventh
        .set_read_timeout(Some(Duration::from_secs(1)))
        .unwrap();
    seventh.write_all(echo("1").as_bytes()).unwrap();
    let refused = read_answer(&mut BufReader::new(seventh), true);
    running.app.is_open.store(true, Ordering::SeqCst);
    assert_eq!(refused.map(|answer| answer.status), Some(503));
    for reader in &mut held {
        assert_eq!(read_answer(reader, true).unwrap().body, b"through");
    }
    // Places that were given back count no more.
    for _ in 0..10 {
        assert_alive(&running);
    }
}

#[test]
fn a_client_that_sends_too_much_still_reads_why() {
    let running = start(|_| {});
    let mut stream = connect(&running);
    let head = echo("").replacen("Content-Length: 0", "Content-Length: 50000000", 1);
    stream.write_all(head.as_bytes()).unwrap();
    for _ in 0..40 {
        // If the server closed at once, this would fail and some systems would drop the answer too.
        stream.write_all(&[b' '; 50_000]).unwrap();
    }
    assert_eq!(
        read_answer(&mut BufReader::new(stream), true)
            .unwrap()
            .status,
        413
    );
}

#[test]
fn slow_requests_and_idle_connections_end() {
    let running = start(|config| (config.request_ms, config.idle_ms) = (300, 700));
    let start = now_millis();
    let mut slow = connect(&running);
    slow.write_all(b"GET / HT").unwrap();
    let mut idle = connect(&running);
    let mut half = connect(&running);
    half.write_all(echo("12345").trim_end_matches("345").as_bytes())
        .unwrap();

    assert_eq!(
        read_answer(&mut BufReader::new(slow), true).unwrap().status,
        408
    );
    assert_eq!(
        read_answer(&mut BufReader::new(half), true).unwrap().status,
        408
    );
    assert!(now_millis().saturating_sub(start) >= 290);
    let mut rest = Vec::new();
    idle.read_to_end(&mut rest).unwrap();
    assert!(rest.is_empty() && now_millis().saturating_sub(start) >= 690);
}

#[test]
fn the_time_for_a_request_starts_anew_with_each() {
    let running = start(|config| (config.request_ms, config.idle_ms) = (300, 2_000));
    let mut stream = connect(&running);
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    for _ in 0..2 {
        let text = echo("[1]");
        let (first, second) = text.split_at(30);
        stream.write_all(first.as_bytes()).unwrap();
        sleep(Duration::from_millis(50));
        stream.write_all(second.as_bytes()).unwrap();
        assert_eq!(read_answer(&mut reader, true).unwrap().status, 200);
        sleep(Duration::from_millis(400));
    }
}

#[test]
fn a_full_table_drops_who_has_waited_longest() {
    let running = start(|config| config.connections = 4);
    let mut busy = connect(&running);
    busy.write_all(get("/gate").as_bytes()).unwrap();
    running.app.wait_inside(1);
    let mut waiting: Vec<TcpStream> = Vec::new();
    for _ in 0..4 {
        waiting.push(connect(&running));
        sleep(Duration::from_millis(30));
    }
    let mut rest = Vec::new();
    waiting[0].read_to_end(&mut rest).unwrap();
    assert!(rest.is_empty());
    for stream in &mut waiting[1..] {
        stream.write_all(echo("1").as_bytes()).unwrap();
        assert!(read_answer(&mut BufReader::new(stream), true).is_some());
    }
    running.app.is_open.store(true, Ordering::SeqCst);
    assert!(
        read_answer(&mut BufReader::new(busy), true).is_some(),
        "work in progress stays"
    );
}

#[test]
fn dribbling_clients_do_not_hold_up_others() {
    let running = Arc::new(start(|_| {}));
    let is_over = Arc::new(AtomicBool::new(false));
    // Three times as many as there are places.
    let mut slow: Vec<TcpStream> = (0..96).map(|_| connect(&running)).collect();
    let over = Arc::clone(&is_over);
    let attack = spawn_named("slow-loris", 256 * 1024, move || {
        let mut bytes = b"GET / HTTP/1.1\r\nHost: localhost\r\nX-Slow: "
            .iter()
            .chain(b"a".iter().cycle());
        while !over.load(Ordering::SeqCst) {
            let byte = bytes.next().copied().unwrap_or(b'a');
            for stream in &mut slow {
                let _ = stream.write_all(&[byte]);
            }
            sleep(Duration::from_millis(10));
        }
    })
    .unwrap();
    let mut slowest = 0;
    for _ in 0..50 {
        let start = now_millis();
        assert_alive(&running);
        slowest = slowest.max(now_millis().saturating_sub(start));
        sleep(Duration::from_millis(5));
    }
    is_over.store(true, Ordering::SeqCst);
    assert!(attack.join().is_ok());
    assert!(slowest < 1_000, "{slowest} ms");
}

#[test]
fn clients_that_do_not_read_hold_no_worker() {
    let running = start(|config| (config.workers, config.write_ms) = (1, 1_000));
    let deaf: Vec<TcpStream> = (0..5)
        .map(|_| {
            let mut stream = connect(&running);
            stream.write_all(get("/big").as_bytes()).unwrap();
            stream
        })
        .collect();
    let start = now_millis();
    for _ in 0..20 {
        assert_alive(&running);
    }
    assert!(now_millis().saturating_sub(start) < 1_000);
    sleep(Duration::from_millis(1_500));
    for stream in deaf {
        let mut got = 0;
        let mut piece = vec![0; 1 << 20];
        let mut stream = stream;
        while let Ok(count) = stream.read(&mut piece) {
            if count == 0 {
                break;
            }
            got += count;
        }
        assert!(got < BIG, "cut off after write_ms");
    }
}

// ---- clients that misbehave

#[test]
fn clients_that_leave_early_do_no_harm() {
    let running = start(|_| {});
    let text = echo("{\"a\":[1,2,3]}");
    for round in 0..150 {
        let mut stream = connect(&running);
        let end = round % (text.len() + 1);
        let _ = stream.write_all(&text.as_bytes()[..end]);
        if round % 3 == 0 {
            // Unread data makes the close a reset.
            let _ = stream.write_all(get("/big").as_bytes());
            sleep(Duration::from_millis(1));
        }
    }
    let mut leaver = connect(&running);
    leaver.write_all(get("/gate").as_bytes()).unwrap();
    running.app.wait_inside(1);
    drop(leaver);
    running.app.is_open.store(true, Ordering::SeqCst);
    assert_alive(&running);
}

#[test]
fn noise_does_no_harm() {
    let running = start(|_| {});
    let mut seed = 0x9e37_79b9_u32;
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    let valid = format!("{}{}", echo("{\"a\":1}"), get("/none"));
    for round in 0..200 {
        let mut bytes = if round % 4 == 0 {
            Vec::new()
        } else {
            valid.clone().into_bytes()
        };
        if bytes.is_empty() {
            bytes.extend((0..random() % 600).map(|_| random().to_le_bytes()[1]));
        }
        for _ in 0..random() % 6 {
            if !bytes.is_empty() {
                let place = random() as usize % bytes.len();
                bytes[place] = random().to_le_bytes()[2];
            }
        }
        let mut stream = connect(&running);
        let _ = stream.write_all(&bytes);
        let _ = stream.shutdown(Shutdown::Write);
        let mut all = Vec::new();
        let _ = stream.read_to_end(&mut all);
        assert!(
            all.is_empty() || all.starts_with(b"HTTP/1.1 "),
            "round {round}"
        );
    }
    assert_alive(&running);
}

// ---- the end, and the log

#[test]
fn a_stop_lets_running_requests_finish() {
    let mut running = start(|_| {});
    let mut idle = connect(&running);
    let mut partial = connect(&running);
    partial.write_all(b"GET / HTTP/1.1\r\n").unwrap();
    let mut busy = connect(&running);
    busy.write_all(get("/gate").as_bytes()).unwrap();
    running.app.wait_inside(1);
    running.stop.stop();
    let mut rest = Vec::new();
    idle.read_to_end(&mut rest).unwrap();
    assert!(rest.is_empty(), "an idle connection ends at once");
    assert!(
        TcpStream::connect(running.address).is_err(),
        "nobody new gets in"
    );
    running.app.is_open.store(true, Ordering::SeqCst);
    let answer = read_answer(&mut BufReader::new(busy), true).unwrap();
    assert_eq!(answer.body, b"through");
    assert!(answer.head.contains("\r\nConnection: close\r\n"));
    let took = running.finish();
    assert!(
        took < 1_500 && running.is_clean.load(Ordering::SeqCst),
        "{took} ms"
    );
    assert_eq!(
        Arc::strong_count(&running.app),
        1,
        "the handler is gone, so the data can be closed"
    );
}

#[test]
fn a_log_that_is_stuck_does_not_keep_the_server_alive() {
    let mut running = start(|config| {
        config.access_log = Box::new(|_| sleep(Duration::from_secs(3600)));
    });
    assert_alive(&running);
    let took = running.finish();
    assert!(
        took < 5_000 && running.is_clean.load(Ordering::SeqCst),
        "{took} ms"
    );
}

#[test]
fn the_log_holds_nothing_personal() {
    let mut running = start(|_| {});
    let secret = "GET /empty?token=SECRET1 HTTP/1.1\r\nHost: localhost\r\nCookie: madang_session=SECRET2\r\n\r\n";
    ask(&running, secret).unwrap();
    ask(&running, &get("/SECRET3")).unwrap();
    ask(&running, &echo("\"SECRET4\"")).unwrap();
    ask(&running, "GET / HTTP/1.1\r\nHost: SECRET5\r\n\r\n").unwrap();
    running.finish();
    let log = lock(&running.app.log).join("\n");
    assert!(
        !log.contains("SECRET") && !log.contains("127.0.0.1"),
        "{log}"
    );
    let shapes: Vec<&str> = log
        .lines()
        .map(|line| line.rsplit_once(' ').map_or("", |(shape, _)| shape))
        .collect();
    assert_eq!(
        shapes,
        [
            "GET /empty 204 8B",
            "GET - 404 23B",
            "POST /echo 200 9B",
            "- - 421 unknown"
        ],
        "all lines are written before the end"
    );
}
