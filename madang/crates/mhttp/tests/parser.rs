use mhttp::inbox::{Arrived, Inbox, Rules, Step};
use mhttp::{Method, target::parse_target};

fn rules() -> Rules {
    Rules {
        hosts: vec!["localhost".to_string(), "[::1]".to_string()],
        body_bytes: 100,
    }
}

/// Every request in `bytes`, and the status of the refusal if there was one.
fn read_all(bytes: &[u8]) -> (Vec<Arrived>, Option<u16>) {
    let mut inbox = Inbox::default();
    inbox.push(bytes);
    drain(&mut inbox)
}

fn drain(inbox: &mut Inbox) -> (Vec<Arrived>, Option<u16>) {
    let mut taken = Vec::new();
    loop {
        match inbox.take_request(&rules()) {
            Step::More => return (taken, None),
            Step::Ready(arrived) => taken.push(*arrived),
            Step::Refused(reject) => return (taken, Some(reject.status)),
        }
    }
}

fn status_of(text: &str) -> Option<u16> {
    let (taken, status) = read_all(text.as_bytes());
    assert!(taken.is_empty(), "taken: {text:?}");
    status
}

fn get_with(fields: &str) -> String {
    format!("GET / HTTP/1.1\r\nHost: localhost\r\n{fields}\r\n")
}

fn post_with(fields: &str, body: &str) -> String {
    format!(
        "POST /a2ui HTTP/1.1\r\nHost: localhost:8069\r\nX-Madang: 1\r\nContent-Type: application/json\r\n{fields}\r\n{body}"
    )
}

#[test]
fn a_request_arrives_with_all_its_parts() {
    let text = "GET /%EC%9E%A5%EB%B6%80/a%20b.js?q=%20&x HTTP/1.1\r\nhOsT: LocalHost:8069\r\nX-Empty:\r\nX-Pad: \t a  b \t\r\n\r\n";
    let (taken, status) = read_all(text.as_bytes());
    assert_eq!((taken.len(), status), (1, None));
    let request = &taken[0].request;
    assert_eq!(
        (request.method, request.path.as_str()),
        (Method::Get, "/장부/a b.js")
    );
    assert_eq!(request.query, "q=%20&x");
    assert_eq!(request.header("x-empty"), Some(""));
    assert_eq!(request.header("x-pad"), Some("a  b"));
    assert!(taken[0].keeps && !taken[0].is_head);
}

#[test]
fn a_body_is_exactly_as_long_as_announced() {
    let text = post_with("Content-Length: 4\r\n", "{\n}\u{1}GET");
    let (taken, status) = read_all(text.as_bytes());
    assert_eq!((taken.len(), status), (1, None));
    assert_eq!(taken[0].request.body, b"{\n}\x01");
}

#[test]
fn requests_can_follow_each_other() {
    let post = post_with("Content-Length: 2\r\n", "{}");
    let text = format!(
        "{post}{}HEAD / HTTP/1.1\r\nHost: localhost\r\n\r\nGET",
        get_with("")
    );
    let (taken, status) = read_all(text.as_bytes());
    assert_eq!(status, None);
    let heads: Vec<_> = taken
        .iter()
        .map(|one| (one.request.method, one.is_head))
        .collect();
    assert_eq!(
        heads,
        [
            (Method::Post, false),
            (Method::Get, false),
            (Method::Get, true)
        ]
    );
}

#[test]
fn old_clients_and_those_who_ask_get_one_answer() {
    let keeps = |text: &str| read_all(text.as_bytes()).0.first().map(|one| one.keeps);
    assert_eq!(
        keeps("GET / HTTP/1.0\r\nHost: localhost\r\n\r\n"),
        Some(false)
    );
    assert_eq!(
        keeps(&get_with("Connection: keep-alive, Close\r\n")),
        Some(false)
    );
    assert_eq!(
        keeps(&get_with("Connection: keep-alive\r\nConnection: close\r\n")),
        Some(false)
    );
    assert_eq!(keeps(&get_with("Connection: keep-alive\r\n")), Some(true));
}

#[test]
fn two_tokens_are_refused() {
    let one = get_with("Authorization: Bearer a\r\n");
    assert_eq!(read_all(one.as_bytes()).0.len(), 1);
    let two = get_with("Authorization: Bearer a\r\nauthorization: Bearer b\r\n");
    assert_eq!(status_of(&two), Some(400));
}

#[test]
fn unclear_lengths_are_refused() {
    let cases = [
        ("Content-Length: 2\r\nContent-Length: 2\r\n", 400),
        ("Content-Length: 2\r\ncontent-length: 3\r\n", 400),
        (
            "Authorization: Bearer a\r\nauthorization: Bearer b\r\n",
            400,
        ),
        ("Content-Length: 2, 2\r\n", 400),
        ("Content-Length: +2\r\n", 400),
        ("Content-Length: -2\r\n", 400),
        ("Content-Length: 0x2\r\n", 400),
        ("Content-Length:\r\n", 400),
        ("Content-Length: 2\r\nTransfer-Encoding: chunked\r\n", 400),
        ("Transfer-Encoding: chunked\r\n", 501),
        ("Transfer-Encoding: identity\r\n", 501),
        ("", 411),
        ("Content-Length: 101\r\n", 413),
        ("Content-Length: 18446744073709551616\r\n", 413),
        ("Content-Length: 2\r\nExpect: 100-continue\r\n", 417),
    ];
    for (fields, status) in cases {
        assert_eq!(
            status_of(&post_with(fields, "{}")),
            Some(status),
            "{fields:?}"
        );
    }
    assert_eq!(status_of(&get_with("Content-Length: 2\r\n")), Some(400));
    let (taken, _) = read_all(post_with("Content-Length: 100\r\n", &"x".repeat(100)).as_bytes());
    assert_eq!(taken.len(), 1);
}

#[test]
fn malformed_heads_are_refused() {
    let host = "Host: localhost\r\n\r\n";
    let cases = [
        (format!("GET /\r\n{host}"), 400),
        (format!("GET  / HTTP/1.1\r\n{host}"), 400),
        (format!("GET / HTTP/1.1 \r\n{host}"), 400),
        (format!("\r\nGET / HTTP/1.1\r\n{host}"), 400),
        (format!("G(T / HTTP/1.1\r\n{host}"), 400),
        (format!("GET / HTTP/2.0\r\n{host}"), 505),
        (format!("GET / http/1.1\r\n{host}"), 400),
        (format!("get / HTTP/1.1\r\n{host}"), 405),
        (format!("DELETE / HTTP/1.1\r\n{host}"), 405),
        (format!("CONNECT localhost:80 HTTP/1.1\r\n{host}"), 405),
        (format!("GET /{} HTTP/1.1\r\n{host}", "a".repeat(5000)), 414),
        (get_with(" folded\r\n"), 400),
        (get_with("Name : x\r\n"), 400),
        (get_with("No colon\r\n"), 400),
        (get_with(": x\r\n"), 400),
        (get_with("이름: x\r\n"), 400),
        (get_with(&"A: b\r\n".repeat(100)), 431),
        (get_with(&format!("A: {}\r\n", "b".repeat(17_000))), 431),
        (get_with("Cookie: a=1\r\nCookie: a=2\r\n"), 400),
    ];
    for (text, status) in cases {
        assert_eq!(status_of(&text), Some(status), "{text:?}");
    }
}

#[test]
fn what_can_not_become_a_request_is_refused_before_it_ends() {
    let cases: [&[u8]; 6] = [
        b"\x16\x03\x01\x02\x00",
        b"GET / HTTP/1.1\nHost",
        b"GET / HTTP/1.1\rHost",
        b"GET / HTTP/1.1\r\r",
        b"GET /\x00",
        b"GET / HTTP/1.1\r\nA: \x7f",
    ];
    for bytes in cases {
        assert_eq!(read_all(bytes).1, Some(400), "{bytes:?}");
    }
    assert_eq!(read_all(&vec![b'a'; 17_000]).1, Some(431));
    let greedy = post_with("Content-Length: 1000\r\n", "");
    assert_eq!(
        status_of(&greedy),
        Some(413),
        "without waiting for the body"
    );
}

#[test]
fn header_values_may_hold_any_text() {
    let mut bytes = b"GET / HTTP/1.1\r\nHost: localhost\r\nCookie: other=".to_vec();
    bytes.extend_from_slice(b"\xff\xea\xb0\x80; mine=1\r\n\r\n");
    let (taken, status) = read_all(&bytes);
    assert_eq!((taken.len(), status), (1, None));
    assert_eq!(taken[0].request.cookie("mine"), Some("1"));
}

#[test]
fn only_clean_targets_pass() {
    let bad = [
        "",
        "*",
        "a",
        "http://localhost/",
        "//evil.example/",
        "/a#b",
        "/a\\b",
        "/%",
        "/%2",
        "/%zz",
        "/%2f",
        "/%5C",
        "/%00",
        "/%0d%0aA",
        "/%7f",
        "/%ff",
        "/%c2%80",
        "/.",
        "/..",
        "/a/../b",
        "/%2e%2e/a",
        "/a/.%2E",
        "/한글",
    ];
    for target in bad {
        assert_eq!(parse_target(target), None, "{target:?}");
    }
    let good = [
        ("/", "/", ""),
        ("/a?", "/a", ""),
        ("/a?b?c=/../%2f", "/a", "b?c=/../%2f"),
        ("/...", "/...", ""),
        ("/%25", "/%", ""),
        ("/a+b", "/a+b", ""),
    ];
    for (target, path, query) in good {
        assert_eq!(
            parse_target(target),
            Some((path.to_string(), query.to_string()))
        );
    }
}

#[test]
fn only_our_own_names_are_served() {
    let get = |host: &str| status_of(&format!("GET / HTTP/1.1\r\n{host}\r\n"));
    let foreign = [
        "evil.example",
        "evil.example:8069",
        "localhost.evil.example",
        "localhost.",
        "127.0.0.2",
        "[::2]:80",
        "::1",
        "user@localhost",
        "",
    ];
    for name in foreign {
        let status = get(&format!("Host: {name}\r\n"));
        assert!(matches!(status, Some(400 | 421)), "{name:?}: {status:?}");
    }
    assert_eq!(get("Host: evil.example\r\n"), Some(421));
    assert_eq!(get(""), Some(400));
    assert_eq!(get("Host: localhost\r\nHost: localhost\r\n"), Some(400));
    for port in ["", "0x50", "123456", "80 "] {
        let status = get(&format!("Host: localhost:{port}a\r\n"));
        assert_eq!(status, Some(400), "{port:?}");
    }
    for name in ["localhost", "LOCALHOST:1", "[::1]", "[::1]:8069"] {
        let text = format!("GET / HTTP/1.1\r\nHost: {name}\r\n\r\n");
        assert_eq!(read_all(text.as_bytes()).0.len(), 1, "{name:?}");
    }
}

#[test]
fn a_foreign_page_can_not_post() {
    let post = |fields: &str| {
        let text = format!(
            "POST /a2ui HTTP/1.1\r\nHost: localhost:8069\r\nContent-Length: 0\r\n{fields}\r\n"
        );
        read_all(text.as_bytes()).1
    };
    let json = "Content-Type: application/json\r\n";
    let mark = "X-Madang: 1\r\n";
    assert_eq!(post(&format!("{json}{mark}")), None);
    assert_eq!(
        post(&format!(
            "Content-Type: Application/JSON; charset=utf-8\r\n{mark}"
        )),
        None
    );
    assert_eq!(post(json), Some(403));
    assert_eq!(post(&format!("{json}X-Madang: 0\r\n")), Some(403));
    assert_eq!(post(mark), Some(415));
    assert_eq!(
        post(&format!("Content-Type: text/plain\r\n{mark}")),
        Some(415)
    );
    assert_eq!(
        post(&format!("Content-Type: application/json-x\r\n{mark}")),
        Some(415)
    );
    for origin in ["http://localhost:8069", "https://LOCALHOST:8069"] {
        assert_eq!(
            post(&format!("{json}{mark}Origin: {origin}\r\n")),
            None,
            "{origin}"
        );
    }
    for origin in [
        "null",
        "http://localhost:3000",
        "http://localhost",
        "http://evil.example",
        "localhost:8069",
        "",
    ] {
        assert_eq!(
            post(&format!("{json}{mark}Origin: {origin}\r\n")),
            Some(403),
            "{origin}"
        );
    }
}

#[test]
fn a_cookie_counts_only_if_it_is_the_only_one() {
    let cookie = |header: &str| {
        let (taken, _) = read_all(get_with(&format!("Cookie: {header}\r\n")).as_bytes());
        taken[0]
            .request
            .cookie("sid")
            .map(|value| value.to_string())
    };
    assert_eq!(cookie("a=1; sid=x=y; b").as_deref(), Some("x=y"));
    assert_eq!(cookie("a=1;sid=").as_deref(), Some(""));
    assert_eq!(cookie("xsid=1; sidx=2; SID=3"), None);
    assert_eq!(cookie("sid=1; sid=1"), None);
    for space in ['\u{a0}', '\u{2000}', '\u{3000}', '\u{85}'] {
        let header = format!("{space}sid=1; sid=2");
        assert_eq!(cookie(&header).as_deref(), Some("2"), "{space:?}");
    }
}

// ---- random input

struct Random(u64);

impl Random {
    /// xorshift64*
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 16
    }

    fn below(&mut self, end: usize) -> usize {
        let end = u64::try_from(end).unwrap_or(u64::MAX).max(1);
        usize::try_from(self.next().checked_rem(end).unwrap_or(0)).unwrap_or(0)
    }

    fn byte(&mut self) -> u8 {
        u8::try_from(self.next() & 0xff).unwrap_or(0)
    }
}

const PIECES: &[&str] = &[
    "\r\n",
    "\r\n\r\n",
    "\r",
    "\n",
    "\0",
    " ",
    "\t",
    ":",
    ",",
    "%",
    "%2e%2e",
    "%00",
    "/",
    "//",
    "?",
    "#",
    "GET ",
    "POST ",
    " HTTP/1.1",
    "HTTP/1.0",
    "Host: localhost\r\n",
    "Content-Length: 5\r\n",
    "Content-Length: 0\r\n",
    "Content-Length: 99999999999999999999\r\n",
    "Transfer-Encoding: chunked\r\n",
    "Connection: close\r\n",
    "X-Madang: 1\r\n",
    "0\r\n\r\n",
    "\u{ff}",
    "한",
    "9",
];

fn mutate(random: &mut Random, bytes: &mut Vec<u8>) {
    let place = random.below(bytes.len().saturating_add(1));
    match random.below(6) {
        0 => {
            if let Some(byte) = bytes.get_mut(place) {
                *byte = random.byte();
            }
        }
        1 => {
            if let Some(byte) = bytes.get_mut(place) {
                *byte ^= 1 << random.below(8);
            }
        }
        2 => bytes.truncate(place),
        3 => {
            let end = place.saturating_add(random.below(20)).min(bytes.len());
            bytes.drain(place..end);
        }
        4 => {
            let end = place.saturating_add(random.below(60)).min(bytes.len());
            let copy: Vec<u8> = bytes.get(place..end).unwrap_or(&[]).to_vec();
            let target = random.below(bytes.len().saturating_add(1));
            bytes.splice(target..target, copy);
        }
        _ => {
            let piece = PIECES
                .get(random.below(PIECES.len()))
                .copied()
                .unwrap_or("");
            bytes.splice(place..place, piece.bytes());
        }
    }
}

fn check_invariants(arrived: &Arrived) {
    let request = &arrived.request;
    assert!(request.path.starts_with('/') && !request.path.starts_with("//"));
    assert!(
        !request
            .path
            .chars()
            .any(|character| character.is_control() || character == '\\')
    );
    assert!(
        !request
            .path
            .split('/')
            .any(|part| part == ".." || part == ".")
    );
    assert!(request.query.bytes().all(|byte| byte.is_ascii_graphic()));
    assert!(request.body.len() <= rules().body_bytes);
    assert_eq!(request.headers.count("host"), 1);
    assert_eq!(request.headers.count("transfer-encoding"), 0);
    match request.method {
        Method::Get => assert!(request.body.is_empty()),
        Method::Post => {
            assert_eq!(request.header("x-madang"), Some("1"));
            let length = request
                .header("content-length")
                .and_then(|text| text.parse::<usize>().ok());
            assert_eq!(length, Some(request.body.len()));
        }
    }
}

/// Parses `bytes` whole and in random pieces, and both must agree.
fn check(random: &mut Random, bytes: &[u8]) -> (usize, Option<u16>) {
    let whole = read_all(bytes);
    let mut inbox = Inbox::default();
    let mut taken = Vec::new();
    let mut status = None;
    let mut rest = bytes;
    while !rest.is_empty() && status.is_none() {
        let size = random.below(rest.len().min(40)).saturating_add(1);
        let (piece, later) = rest.split_at(size.min(rest.len()));
        inbox.push(piece);
        let (some, refused) = drain(&mut inbox);
        taken.extend(some);
        status = refused;
        rest = later;
    }
    assert!(
        whole == (taken, status),
        "{:?}",
        String::from_utf8_lossy(bytes)
    );
    whole.0.iter().for_each(check_invariants);
    (whole.0.len(), whole.1)
}

#[test]
fn random_bytes_do_no_harm() {
    let mut random = Random(0x6d61_6461_6e67);
    for _ in 0..60_000 {
        let length = random.below(120);
        let bytes: Vec<u8> = (0..length).map(|_| random.byte()).collect();
        let (taken, _) = check(&mut random, &bytes);
        assert_eq!(taken, 0);
    }
}

#[test]
fn mutated_requests_do_no_harm() {
    let seeds = [
        get_with("Cookie: a=1; b=2\r\nIf-None-Match: \"x\", W/\"y\"\r\nConnection: keep-alive\r\n"),
        post_with(
            "Content-Length: 13\r\nOrigin: http://localhost:8069\r\n",
            "{\"a\":[1,2,3]}",
        ),
        format!(
            "{}{}",
            post_with("Content-Length: 2\r\n", "{}"),
            get_with("")
        ),
        "HEAD /a/b%20c.js?v=1 HTTP/1.0\r\nHost: [::1]:80\r\n\r\n".to_string(),
    ];
    let mut random = Random(20_261_224);
    let (mut ready, mut refused, mut incomplete) = (0usize, 0usize, 0usize);
    for round in 0..120_000usize {
        let seed = seeds.get(round & 3).map_or("", |seed| seed.as_str());
        let mut bytes = seed.as_bytes().to_vec();
        for _ in 0..=random.below(4) {
            mutate(&mut random, &mut bytes);
        }
        let (taken, status) = check(&mut random, &bytes);
        ready = ready.saturating_add(taken);
        match status {
            Some(status) => {
                assert!((400..600).contains(&status));
                refused = refused.saturating_add(1);
            }
            None => incomplete = incomplete.saturating_add(1),
        }
    }
    // The mutations are mild enough to reach every outcome often.
    assert!(
        ready > 5_000 && refused > 5_000 && incomplete > 5_000,
        "{ready} {refused} {incomplete}"
    );
}
