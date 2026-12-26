use mbase::{Clock, DateTime, Error};
use mhttp::places::{Waiting, who_leaves};
use mhttp::steady::Steady;
use mhttp::{Assets, LoginGuard, Method, Request, SessionRules, Sessions, StopFlag};
use std::io::Read;
use std::net::IpAddr;
use std::sync::{Arc, mpsc};

#[cfg(test)]
fn clock() -> Arc<Clock> {
    Arc::new(Clock::fixed(DateTime::from_secs(1_000_000).unwrap()))
}

#[cfg(test)]
fn pass(clock: &Clock, secs: i64) {
    clock.set(clock.now().add_secs(secs).unwrap());
}

/// A request with the cookie that a browser keeps after this `Set-Cookie`.
#[cfg(test)]
fn with_cookie(set_cookie: &str) -> Request {
    let mut request = Request::new(Method::Post, "/a2ui", "{}");
    let (pair, _) = set_cookie.split_once(';').unwrap();
    request
        .headers
        .add("Cookie", &format!("theme=dark; {pair}"));
    request
}

// ---- sessions

const RULES: SessionRules = SessionRules {
    cookie: "madang_session",
    idle_secs: 100,
    total_secs: 250,
    is_https: false,
};

#[test]
fn a_session_is_found_by_its_cookie_only() {
    let sessions = Sessions::new(clock(), RULES);
    let stranger = Request::new(Method::Post, "/a2ui", "{}");
    let (session, cookie) = sessions.create(&stranger, 7).unwrap();
    assert_eq!(sessions.find(&with_cookie(&cookie)), Some(session));
    assert_eq!(session.user, 7);
    assert_eq!(sessions.find(&stranger), None);
    let wrong = cookie.replacen("madang_session=", "madang_session=0", 1);
    assert_eq!(sessions.find(&with_cookie(&wrong)), None);
    assert_eq!(sessions.find(&with_cookie("madang_session=; x")), None);
    assert!(cookie.ends_with("; Path=/; Max-Age=250; HttpOnly; SameSite=Strict"));
    let token = cookie.split(['=', ';']).nth(1).unwrap();
    assert_eq!(token.len(), 64);
    assert!(
        !format!("{sessions:?}").contains(token),
        "only a hash is kept"
    );
}

#[test]
fn https_makes_the_cookie_secure() {
    let rules = SessionRules {
        is_https: true,
        ..RULES
    };
    let sessions = Sessions::new(clock(), rules);
    let (_, cookie) = sessions
        .create(&Request::new(Method::Post, "/", ""), 1)
        .unwrap();
    assert!(cookie.ends_with("; Secure") && sessions.clear_cookie().contains("Max-Age=0"));
}

/// Another site under the same domain can set a cookie for all of it, but none whose name starts with `__Host-`.
#[test]
fn with_https_a_cookie_of_a_neighbour_site_does_not_count() {
    let rules = SessionRules {
        is_https: true,
        ..RULES
    };
    let sessions = Sessions::new(clock(), rules);
    let (session, cookie) = sessions
        .create(&Request::new(Method::Post, "/", ""), 1)
        .unwrap();
    assert!(cookie.starts_with("__Host-madang_session="), "{cookie}");
    assert_eq!(sessions.find(&with_cookie(&cookie)), Some(session));
    let planted = cookie.replacen("__Host-", "", 1);
    assert_eq!(sessions.find(&with_cookie(&planted)), None);
    let disguised = format!("\u{2000}{cookie}");
    assert_eq!(sessions.find(&with_cookie(&disguised)), None);
}

#[test]
fn a_session_ends_when_unused_and_when_old() {
    let clock = clock();
    let sessions = Sessions::new(Arc::clone(&clock), RULES);
    let nobody = Request::new(Method::Post, "/", "");
    let (first, cookie) = sessions.create(&nobody, 1).unwrap();
    let browser = with_cookie(&cookie);
    for _ in 0..2 {
        pass(&clock, 99);
        assert_eq!(sessions.find(&browser), Some(first), "use keeps it alive");
    }
    pass(&clock, 52);
    assert!(!sessions.is_live(first.id));
    assert_eq!(sessions.find(&browser), None, "250 seconds are the limit");
    let (second, cookie) = sessions.create(&nobody, 1).unwrap();
    pass(&clock, 100);
    assert_eq!(
        sessions.find(&with_cookie(&cookie)),
        None,
        "idle for 100 seconds"
    );
    assert!(second.id > first.id);
}

#[test]
fn a_login_ends_the_session_that_came_with_it() {
    let sessions = Sessions::new(clock(), RULES);
    let (old, cookie) = sessions
        .create(&Request::new(Method::Post, "/", ""), 1)
        .unwrap();
    let browser = with_cookie(&cookie);
    let (new, _) = sessions.create(&browser, 2).unwrap();
    assert_eq!(sessions.find(&browser), None);
    assert!(!sessions.is_live(old.id) && sessions.is_live(new.id));
}

#[test]
fn a_new_token_replaces_the_old_one_but_not_the_age() {
    let clock = clock();
    let sessions = Sessions::new(Arc::clone(&clock), RULES);
    let (session, first) = sessions
        .create(&Request::new(Method::Post, "/", ""), 1)
        .unwrap();
    pass(&clock, 90);
    let second = sessions.rotate(session.id).unwrap().unwrap();
    assert!(second.contains("Max-Age=160;"));
    assert_eq!(sessions.find(&with_cookie(&first)), None);
    assert_eq!(sessions.find(&with_cookie(&second)), Some(session));
    sessions.revoke(session.id);
    assert_eq!(sessions.find(&with_cookie(&second)), None);
    assert_eq!(sessions.rotate(session.id).unwrap(), None);
}

#[test]
fn sessions_of_a_user_end_together_and_are_limited() {
    let clock = clock();
    let sessions = Sessions::new(Arc::clone(&clock), RULES);
    let nobody = Request::new(Method::Post, "/", "");
    let (other, _) = sessions.create(&nobody, 2).unwrap();
    let mut own = Vec::new();
    for _ in 0..11 {
        pass(&clock, 1);
        own.push(sessions.create(&nobody, 1).unwrap().0.id);
    }
    let live: Vec<bool> = own.iter().map(|id| sessions.is_live(*id)).collect();
    assert_eq!(
        (live[0], live.iter().filter(|live| **live).count()),
        (false, 10)
    );
    sessions.revoke_user(1, Some(own[5]));
    assert!(sessions.is_live(own[5]) && !sessions.is_live(own[6]) && sessions.is_live(other.id));
    sessions.revoke_user(1, None);
    assert!(!sessions.is_live(own[5]) && sessions.is_live(other.id));
}

// ---- login limits

#[cfg(test)]
fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

/// Someone with an account of their own logs in between two guesses.
fn own_login(guard: &LoginGuard, peer: IpAddr) {
    if guard.attempt("mallory", peer).is_ok() {
        guard.succeeded("mallory", peer);
    }
}

/// How many attempts pass before the first one that has to wait.
fn free_attempts(guard: &LoginGuard, account: &str, peer: IpAddr) -> usize {
    (0..1000)
        .take_while(|_| guard.attempt(account, peer).is_ok())
        .count()
}

#[test]
fn guessing_one_account_soon_has_to_wait() {
    let clock = clock();
    let guard = LoginGuard::new(Arc::clone(&clock));
    let here = ip("10.0.0.1");
    assert_eq!(free_attempts(&guard, "kim", here), 5);
    let message = guard.attempt("kim", here).unwrap_err().user_message();
    assert!(message.contains("60초"), "{message}");
    pass(&clock, 59);
    assert!(guard.attempt("kim", here).is_err());
    pass(&clock, 1);
    assert_eq!(free_attempts(&guard, "kim", here), 1, "one a minute");
    assert!(
        guard.attempt("kim", ip("10.0.0.2")).is_ok(),
        "the owner elsewhere is not locked out"
    );
    assert!(guard.attempt("lee", here).is_ok());
    pass(&clock, 600);
    assert_eq!(free_attempts(&guard, "kim", here), 5, "forgotten");
}

#[test]
fn a_success_forgives_only_its_own_account() {
    let guard = LoginGuard::new(clock());
    let here = ip("10.0.0.1");
    for _ in 0..4 {
        guard.attempt("kim", here).unwrap();
    }
    guard.attempt("kim", here).unwrap();
    guard.succeeded("kim", here);
    // 4 failures from this address are left of 20, so 16 more names can be tried.
    let tried = (0..100).take_while(|number| {
        own_login(&guard, here);
        guard.attempt(&format!("name{number}"), here).is_ok()
    });
    assert_eq!(tried.count(), 16);
}

#[test]
fn an_address_and_an_account_have_limits_of_their_own() {
    let guard = LoginGuard::new(clock());
    let from_one =
        (0..100).take_while(|number| guard.attempt(&format!("a{number}"), ip("10.0.0.1")).is_ok());
    assert_eq!(from_one.count(), 20);
    let on_one = (0..200).take_while(|number| {
        guard
            .attempt("admin", ip(&format!("10.1.0.{number}")))
            .is_ok()
    });
    assert_eq!(on_one.count(), 50);
}

#[test]
fn guessers_everywhere_do_not_lock_the_owner_out_at_home() {
    let clock = clock();
    let guard = LoginGuard::new(Arc::clone(&clock));
    let home = ip("10.0.0.1");
    guard.attempt("kim", home).unwrap();
    guard.succeeded("kim", home);
    let guess_everywhere = || {
        (0..250)
            .filter(|number| {
                guard
                    .attempt("kim", ip(&format!("10.1.0.{number}")))
                    .is_ok()
            })
            .count()
    };
    assert_eq!(guess_everywhere(), 50);
    for _ in 0..3 {
        pass(&clock, 10);
        assert_eq!(guess_everywhere(), 1, "they take each new chance");
        guard.attempt("kim", home).unwrap();
        guard.succeeded("kim", home);
        assert_eq!(guess_everywhere(), 0, "which gives them no other");
    }
    assert!(guard.attempt("kim", ip("10.2.0.1")).is_err());
    assert_eq!(
        free_attempts(&guard, "kim", home),
        5,
        "guessing at home stays slow"
    );
}

#[test]
fn an_ipv6_network_counts_as_one_address() {
    let guard = LoginGuard::new(clock());
    let peers = (0..100).map(|number| ip(&format!("2001:db8:1:2::{number:x}")));
    assert_eq!(
        peers
            .take_while(|peer| guard.attempt("kim", *peer).is_ok())
            .count(),
        5
    );
    assert!(guard.attempt("kim", ip("2001:db8:1:3::1")).is_ok());
    assert_eq!(free_attempts(&guard, "lee", ip("::ffff:10.0.0.9")), 5);
    assert!(
        guard.attempt("lee", ip("10.0.0.9")).is_err(),
        "the same IPv4 address"
    );
}

#[test]
fn a_clock_that_is_set_back_locks_nobody_out() {
    let clock = clock();
    let guard = LoginGuard::new(Arc::clone(&clock));
    let here = ip("10.0.0.1");
    assert_eq!(free_attempts(&guard, "kim", here), 5);
    pass(&clock, -500_000);
    assert!(guard.attempt("kim", here).is_err());
    let message = guard.attempt("kim", here).unwrap_err().user_message();
    assert!(message.contains("60초"), "{message}");
    pass(&clock, 60);
    assert!(guard.attempt("kim", here).is_ok());
}

#[test]
fn a_flood_of_names_does_not_free_the_account_under_attack() {
    let clock = clock();
    let guard = LoginGuard::new(Arc::clone(&clock));
    let here = ip("10.0.0.1");
    assert_eq!(free_attempts(&guard, "admin", here), 5);
    for number in 0..10_050u32 {
        let peer = ip(&format!("2001:db8:{:x}:{:x}::1", number >> 8, number & 255));
        guard.attempt(&format!("x{number}"), peer).unwrap();
    }
    assert!(guard.attempt("admin", here).is_err());
}

// ---- places for connections

#[cfg(test)]
fn waiting(id: u64, since: u64, peer: &str) -> Waiting {
    Waiting {
        id,
        since,
        peer: ip(peer),
    }
}

#[test]
fn who_opens_many_connections_loses_its_own_places() {
    let mut all = vec![waiting(1, 10, "10.0.0.1"), waiting(2, 20, "10.0.0.2")];
    assert_eq!(who_leaves(&all), Some(1), "who has waited longest");
    all.push(waiting(3, 40, "10.0.0.2"));
    assert_eq!(who_leaves(&all), Some(2), "the older one of two");
    all.push(waiting(4, 50, "2001:db8::1"));
    all.push(waiting(5, 45, "2001:db8::2:3"));
    all.push(waiting(6, 60, "2001:db8::4:5:6"));
    assert_eq!(who_leaves(&all), Some(5), "a /64 is one client");
    all.push(waiting(7, 70, "::ffff:10.0.0.1"));
    all.push(waiting(8, 80, "10.0.0.1"));
    assert_eq!(who_leaves(&all), Some(1), "one IPv4 address in two forms");
    assert_eq!(who_leaves(&[]), None);
}

// ---- requests

#[test]
fn json_with_very_many_values_is_refused() {
    let parse = |body: &str| Request::new(Method::Post, "/a2ui", body).json();
    let zeros = |count: usize| format!("[{}0]", "0,".repeat(count));
    let list = parse(&zeros(50_000)).unwrap();
    assert_eq!(list.as_arr().unwrap().len(), 50_001);
    for body in [
        zeros(150_000),
        format!("[{}0]", "[],".repeat(75_000)),
        format!("[{}0]", "{\"a\":0},".repeat(75_000)),
    ] {
        assert!(matches!(parse(&body), Err(Error::Invalid(_))));
    }
    let text = format!("\"{}\"", "가".repeat(300_000));
    assert!(parse(&text).is_ok(), "long text is one value");
}

// ---- assets, clock, stop flag

#[cfg(test)]
fn asset_folder(name: &str) -> String {
    let folder = std::env::temp_dir().join(format!("mhttp-{name}-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("img")).unwrap();
    folder.to_str().unwrap().to_string()
}

#[test]
fn assets_come_from_the_list_that_was_read() {
    let folder = asset_folder("assets");
    for (name, text) in [
        ("index.html", "<p>"),
        ("app.js", "1"),
        ("img/a b.svg", "<svg/>"),
        (".secret.txt", "x"),
        ("notes.md", "x"),
    ] {
        std::fs::write(format!("{folder}/{name}"), text).unwrap();
    }
    std::os::unix::fs::symlink("/etc/hosts", format!("{folder}/hosts.txt")).unwrap();
    let assets = Assets::load(&folder).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();

    let get = |path: &str| assets.respond(&Request::new(Method::Get, path, ""));
    let page = get("/").unwrap();
    assert_eq!((page.status(), page.body()), (200, b"<p>".as_slice()));
    assert_eq!(
        page.header_value("content-type"),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(
        get("/img/a b.svg").unwrap().header_value("content-type"),
        Some("image/svg+xml")
    );
    for path in [
        "/.secret.txt",
        "/notes.md",
        "/hosts.txt",
        "/img",
        "/img/",
        "/APP.JS",
        "/app.js/",
    ] {
        assert!(get(path).is_none(), "{path}");
    }
    assert!(
        assets
            .respond(&Request::new(Method::Post, "/app.js", ""))
            .is_none()
    );

    let etag = get("/app.js")
        .unwrap()
        .header_value("etag")
        .unwrap()
        .to_string();
    let ask = |wanted: &str| {
        let mut request = Request::new(Method::Get, "/app.js", "");
        request.headers.add("If-None-Match", wanted);
        assets.respond(&request).unwrap().status()
    };
    assert_eq!(
        (ask(&etag), ask(&format!("\"x\", W/{etag}")), ask("*")),
        (304, 304, 304)
    );
    assert_eq!((ask("\"x\""), ask("")), (200, 200));
}

/// Two servers of one folder, each with a page of its own.
#[test]
fn a_server_shows_only_its_own_page() {
    let folder = asset_folder("pages");
    for (name, text) in [
        ("index.html", "one"),
        ("admin.html", "two"),
        ("app.js", "1"),
    ] {
        std::fs::write(format!("{folder}/{name}"), text).unwrap();
    }
    let load = |name: &str| Assets::load(&folder).unwrap().with_page(name);
    for (name, text) in [("index.html", "one"), ("admin.html", "two")] {
        let assets = load(name).unwrap();
        let get = |path: &str| assets.respond(&Request::new(Method::Get, path, ""));
        for path in ["/", "/index.html"] {
            assert_eq!(get(path).unwrap().body(), text.as_bytes(), "{name} {path}");
        }
        assert!(get("/admin.html").is_none());
        assert!(get("/app.js").is_some());
    }
    assert!(load("other.html").is_err());
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_folder_without_a_start_page_is_an_error() {
    let folder = asset_folder("empty");
    assert!(Assets::load(&folder).is_err());
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(Assets::load(&folder).is_err());
}

#[test]
fn time_goes_on_when_the_clock_is_set() {
    let mut steady = Steady::new(5_000);
    assert_eq!(steady.advance(5_020), 20);
    assert_eq!(steady.advance(1_000), 20, "set back");
    assert_eq!(steady.advance(1_030), 50);
    assert_eq!(steady.advance(9_000_000), 1_050, "set forward");
    assert_eq!(steady.advance(i64::MIN), 1_050);
    assert_eq!(steady.advance(i64::MAX), 2_050);
}

/// Ends when its sender is gone, as stdin does when the parent process is.
struct Pipe(mpsc::Receiver<u8>);

impl Read for Pipe {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        match (self.0.recv(), buffer.first_mut()) {
            (Ok(byte), Some(place)) => {
                *place = byte;
                Ok(1)
            }
            _ => Ok(0),
        }
    }
}

#[test]
fn the_end_of_the_input_stops_the_server() {
    let stop = StopFlag::new();
    let (sender, receiver) = mpsc::channel();
    stop.stop_at_end(Pipe(receiver)).unwrap();
    sender.send(b'x').unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert!(!stop.is_stopped(), "input is not an end");
    drop(sender);
    for _ in 0..200 {
        if stop.is_stopped() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("still running");
}
