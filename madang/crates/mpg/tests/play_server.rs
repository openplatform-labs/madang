//! A server that knows the password and keeps count of what it is asked for.

use mbase::crypto::{hmac_sha256, pbkdf2_sha256};
use mpg::{Client, Place, Trouble, to_base64};
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;

const SALT: &[u8] = b"0123456789abcdef";

fn read(stream: &mut TcpStream, count: usize) -> io::Result<Vec<u8>> {
    let mut bytes = vec![0; count];
    stream.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn length(bytes: &[u8]) -> usize {
    let bytes = bytes.first_chunk::<4>().copied().unwrap_or_default();
    let length = usize::try_from(u32::from_be_bytes(bytes)).unwrap_or(4);
    length.saturating_sub(4)
}

fn hear(stream: &mut TcpStream) -> io::Result<(u8, Vec<u8>)> {
    let letter = read(stream, 1)?.first().copied().unwrap_or(0);
    let head = read(stream, 4)?;
    Ok((letter, read(stream, length(&head))?))
}

fn message(letter: u8, content: &[u8]) -> Vec<u8> {
    let mut bytes = vec![letter];
    let size = i32::try_from(content.len().saturating_add(4)).unwrap_or(0);
    bytes.extend_from_slice(&size.to_be_bytes());
    bytes.extend_from_slice(content);
    bytes
}

fn login(kind: i32, text: &str) -> Vec<u8> {
    message(b'R', &[&kind.to_be_bytes()[..], text.as_bytes()].concat())
}

/// Serves one client. The statement `bad` is refused, and everything after it is skipped.
fn serve(mut stream: TcpStream, password: &str) -> io::Result<()> {
    let head = read(&mut stream, 4)?;
    read(&mut stream, length(&head))?;
    stream.write_all(&login(10, "SCRAM-SHA-256\0\0"))?;
    let (_, hello) = hear(&mut stream)?;
    let hello = String::from_utf8_lossy(&hello).to_string();
    let first = hello.split_once("n,,").map_or("", |(_, first)| first);
    let nonce = first.split_once("r=").map_or("", |(_, nonce)| nonce);
    let challenge = format!("r={nonce}server,s={},i=4096", to_base64(SALT));
    stream.write_all(&login(11, &challenge))?;
    let (_, answer) = hear(&mut stream)?;
    let answer = String::from_utf8_lossy(&answer).to_string();
    let bare = answer.split_once(",p=").map_or("", |(bare, _)| bare);
    let salted = pbkdf2_sha256(password.as_bytes(), SALT, 4096, 32).unwrap_or_default();
    let key = hmac_sha256(&salted, b"Server Key");
    let sign = hmac_sha256(&key, format!("{first},{challenge},{bare}").as_bytes());
    stream.write_all(&login(12, &format!("v={}", to_base64(&sign))))?;
    stream.write_all(&login(0, ""))?;
    stream.write_all(&message(b'Z', b"I"))?;
    let (mut count, mut is_bad, mut lines) = (0_usize, false, Vec::new());
    while let Ok((letter, content)) = hear(&mut stream) {
        let mut out = Vec::new();
        match letter {
            b'P' if content.windows(3).any(|word| word == b"bad") => {
                is_bad = true;
                out = message(b'E', b"C42601\0Mno such words\0\0");
            }
            b'P' if content.windows(3).any(|word| word == b"end") => {
                out = message(b'E', b"SFATAL\0C57P01\0Mgoing down\0\0");
            }
            b'E' if !is_bad => {
                count = count.saturating_add(1);
                out = message(b'C', format!("INSERT 0 {count}\0").as_bytes());
            }
            b'S' => {
                is_bad = false;
                out = message(b'Z', b"I");
            }
            b'Q' if content.starts_with(b"copy t from") => out = message(b'G', &[0; 3]),
            b'Q' if content.starts_with(b"copy t to") => {
                for line in lines.split_inclusive(|byte: &u8| *byte == b'\n') {
                    out.extend(message(b'd', line));
                }
                out.extend(message(b'c', b""));
                out.extend(message(b'C', b"COPY\0"));
                out.extend(message(b'Z', b"I"));
            }
            b'Q' => {
                out = message(b'D', b"\0\x02\0\0\0\x02ab\xff\xff\xff\xff");
                out.extend(message(b'C', b"SELECT 1\0"));
                out.extend(message(b'Z', b"I"));
            }
            b'd' => lines.extend_from_slice(&content),
            b'c' => {
                out = message(b'C', b"COPY\0");
                out.extend(message(b'Z', b"I"));
            }
            _ => {}
        }
        stream.write_all(&out)?;
    }
    Ok(())
}

fn connect(password: &'static str) -> Result<Client, Trouble> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    thread::Builder::new().spawn(move || {
        if let Ok((stream, _)) = listener.accept() {
            let _ = serve(stream, password);
        }
    })?;
    Client::connect(&Place {
        address,
        user: "madang".to_string(),
        database: "madang".to_string(),
        password: "pencil".to_string(),
        application: "test".to_string(),
        patience_secs: 10,
    })
}

#[test]
fn a_server_with_another_password_is_no_server_of_ours() {
    assert!(matches!(connect("other"), Err(Trouble::Lost(_))));
}

#[test]
fn rows_with_and_without_values() {
    let mut client = connect("pencil").unwrap();
    let rows = client.simple("select").unwrap();
    assert_eq!(rows, vec![vec![Some("ab".to_string()), None]]);
}

/// Far more than the buffers between the two can hold.
#[test]
fn many_statements_without_a_standstill() {
    let mut client = connect("pencil").unwrap();
    client.prepare("put", "insert").unwrap();
    let long = Some("x".repeat(200));
    for _ in 0..50_000 {
        client.run("put", &[long.clone(), None]).unwrap();
    }
    assert_eq!(client.end().unwrap().1, "INSERT 0 50000");
}

#[test]
fn after_a_refusal_the_connection_goes_on() {
    let mut client = connect("pencil").unwrap();
    client.once("bad", &[]).unwrap();
    client.once("good", &[]).unwrap();
    let refused = client.end().unwrap_err();
    assert!(matches!(refused, Trouble::Refused { code, .. } if code == "42601"));
    client.once("good", &[]).unwrap();
    assert_eq!(client.end().unwrap().1, "INSERT 0 1");
}

#[test]
fn after_a_fatal_error_nobody_knows_what_was_done() {
    let mut client = connect("pencil").unwrap();
    client.once("end", &[]).unwrap();
    assert!(matches!(client.end(), Err(Trouble::Lost(_))));
}

#[test]
fn a_server_elsewhere_is_refused() {
    let place = Place {
        address: "192.0.2.1:5432".parse().unwrap(),
        user: "madang".to_string(),
        database: "madang".to_string(),
        password: "pencil".to_string(),
        application: "test".to_string(),
        patience_secs: 1,
    };
    assert!(matches!(Client::connect(&place), Err(Trouble::Lost(_))));
}

#[test]
fn lines_go_in_and_come_out() {
    let mut client = connect("pencil").unwrap();
    let mut left = 30_000;
    client
        .copy_in("copy t from stdin", |out| {
            if left > 0 {
                out.extend_from_slice(format!("line {left}\n").as_bytes());
                left -= 1;
            }
            Ok(())
        })
        .unwrap();
    let mut count = 0;
    client
        .copy_out("copy t to stdout", |line| {
            count += line.iter().filter(|byte| **byte == b'\n').count();
            Ok(())
        })
        .unwrap();
    assert_eq!(count, 30_000);
}
