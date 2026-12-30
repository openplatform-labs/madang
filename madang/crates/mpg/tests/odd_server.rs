//! A server that says anything must never make the client fail in another way than by an error.

use mpg::{Client, Place};
use std::io::{self, Read, Write};
use std::net::TcpListener;
use std::thread;

/// Whether the client came in.
fn against(answer: Vec<u8>) -> io::Result<bool> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    let work = move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let mut hello = [0; 512];
        let _ = stream.read(&mut hello);
        let _ = stream.write_all(&answer);
    };
    let server = thread::Builder::new().spawn(work)?;
    let place = Place {
        address,
        user: "madang".to_string(),
        database: "madang".to_string(),
        password: "pencil".to_string(),
        application: "test".to_string(),
        patience_secs: 2,
    };
    let came_in = Client::connect(&place).is_ok();
    let _ = server.join();
    Ok(came_in)
}

fn message(letter: u8, content: &[u8]) -> Vec<u8> {
    let mut bytes = vec![letter];
    let size = i32::try_from(content.len().saturating_add(4)).unwrap_or(0);
    bytes.extend_from_slice(&size.to_be_bytes());
    bytes.extend_from_slice(content);
    bytes
}

#[test]
fn nobody_gets_the_password_in_clear_and_nobody_is_trusted() {
    let ready = message(b'Z', b"I");
    // 0: come in, 3: the password in clear, 5: MD5.
    for kind in [0, 3, 5] {
        let demand = message(b'R', &i32::to_be_bytes(kind));
        assert!(
            !against([demand, ready.clone()].concat()).unwrap(),
            "{kind}"
        );
    }
}

#[test]
fn nonsense_is_an_error() {
    let scram = [&10_i32.to_be_bytes()[..], b"SCRAM-SHA-256\0\0"].concat();
    let mut answers = vec![
        Vec::new(),
        vec![b'R'],
        vec![b'R', 0, 0, 0, 0],
        vec![b'R', 0xff, 0xff, 0xff, 0xff],
        vec![b'R', 0x7f, 0xff, 0xff, 0xff],
        message(b'R', b""),
        message(b'R', b"\0\0"),
        message(b'E', b"Mno end"),
        message(b'E', b""),
        message(b'R', &scram),
        [message(b'R', &scram), message(b'R', b"\0\0\0\x0b\xff\xfe")].concat(),
    ];
    let mut seed = 1_u32;
    for size in 1..60 {
        let mut bytes = vec![b'R'];
        for _ in 0..size {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            bytes.push(seed.to_be_bytes()[0]);
        }
        answers.push(bytes);
    }
    for answer in answers {
        assert!(!against(answer.clone()).unwrap(), "{answer:?}");
    }
}
