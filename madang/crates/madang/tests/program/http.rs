//! The whole way of a request, over a socket.

use mbase::platform::spawn_named;
use mbase::{Error, Res};
use mhttp::{Assets, Request, Server, StopFlag};
use mprogram::config::{Wish, read};
use mprogram::{first_start, serve, standard};
use mui::testing::open;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;

const PASSWORD: &str = "a-password-for-tests";

/// Runs `work` against a server on a free port.
fn with_server<F: Fn(SocketAddr) -> Res<()>>(work: F) -> Res<()> {
    let args = ["--port=0".to_string()];
    let Wish::Serve(config) = read(&args, |_| Ok(None))? else {
        return Err(Error::Bug("no config".to_string()));
    };
    let app = open(standard::MODULES)?;
    first_start::prepare(&app, Path::new("/nowhere"), Some(PASSWORD), None)?;
    let server = Server::bind(serve::settings(&config.office), Assets::none())?;
    let address = server.address();
    let stop = StopFlag::new();
    let flag = stop.clone();
    let answer = move |request: Request| serve::answer(&app, &request, &StopFlag::new(), None);
    let running = spawn_named("server", 1024 * 1024, move || {
        let ended = server.run(Box::new(answer), &flag);
        ended.expect("it stops when asked");
    })?;
    let result = work(address);
    stop.stop();
    let ended = running.join();
    ended.map_err(|_| Error::Bug("the server has failed".to_string()))?;
    result
}

fn send(to: SocketAddr, head: &str, body: &str) -> Res<String> {
    let mut stream = TcpStream::connect(to)?;
    let length = body.len();
    let text = format!(
        "{head}\r\nHost: localhost\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
    );
    stream.write_all(text.as_bytes())?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    Ok(answer)
}

fn status(answer: &str) -> &str {
    answer.split(' ').nth(1).unwrap()
}

const POST: &str = "POST /a2ui HTTP/1.1\r\nX-Madang: 1\r\nContent-Type: application/json";

#[test]
fn only_our_own_page_can_talk_to_the_application() -> Res<()> {
    with_server(|to| {
        let start = r#"{"messages":[],"metadata":{"rid":"a"}}"#;
        for (head, wanted) in [
            (POST, "200"),
            (
                "POST /a2ui HTTP/1.1\r\nContent-Type: application/json",
                "403",
            ),
            ("POST /a2ui HTTP/1.1\r\nX-Madang: 1", "415"),
            (
                "POST /a2ui HTTP/1.1\r\nX-Madang: 1\r\nContent-Type: text/plain",
                "415",
            ),
            (
                "POST /a2ui HTTP/1.1\r\nX-Madang: 1\r\nContent-Type: application/json\r\nOrigin: http://evil",
                "403",
            ),
            (
                "POST /other HTTP/1.1\r\nX-Madang: 1\r\nContent-Type: application/json",
                "404",
            ),
        ] {
            assert_eq!(status(&send(to, head, start)?), wanted, "{head}");
        }
        assert_eq!(status(&send(to, POST, "not json")?), "400");
        let mut stream = TcpStream::connect(to)?;
        stream.write_all(b"GET /health HTTP/1.1\r\nHost: evil.example\r\n\r\n")?;
        let mut answer = [0u8; 12];
        stream.read_exact(&mut answer)?;
        assert_eq!(&answer, b"HTTP/1.1 421");
        Ok(())
    })
}

#[test]
fn it_says_that_it_is_well_and_nothing_else_in_passing() -> Res<()> {
    with_server(|to| {
        let mut answers = Vec::new();
        for path in ["/health", "/a2ui", "/", "/etc/passwd"] {
            let mut stream = TcpStream::connect(to)?;
            let head =
                format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
            stream.write_all(head.as_bytes())?;
            let mut answer = String::new();
            stream.read_to_string(&mut answer)?;
            answers.push(status(&answer).to_string());
        }
        assert_eq!(answers, ["200", "404", "404", "404"]);
        Ok(())
    })
}

#[test]
fn a_login_gives_a_cookie_that_scripts_cannot_read() -> Res<()> {
    with_server(|to| {
        let login = |password: &str| {
            let context = format!(r#"{{"login":"admin","password":"{password}"}}"#);
            let action = format!(r#"{{"name":"auth.login","context":{context}}}"#);
            format!(r#"{{"messages":[{{"action":{action}}}],"metadata":{{"rid":"b"}}}}"#)
        };
        let wrong = send(to, POST, &login("wrong"))?;
        assert_eq!(status(&wrong), "200");
        assert!(!wrong.contains("Set-Cookie"));
        let right = send(to, POST, &login(PASSWORD))?;
        let cookie = right.lines().find(|line| line.starts_with("Set-Cookie: "));
        let cookie = cookie.unwrap();
        assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"));
        assert!(right.contains("AppShell"));
        let token = cookie.trim_start_matches("Set-Cookie: ").split(';').next();
        let head = format!("{POST}\r\nCookie: {}", token.unwrap());
        let start = r#"{"messages":[],"metadata":{"rid":"c"}}"#;
        assert!(send(to, &head, start)?.contains("AppShell"));
        assert!(!send(to, POST, start)?.contains("AppShell"));
        Ok(())
    })
}
