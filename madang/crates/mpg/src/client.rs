use crate::Place;
use crate::login::{self, MECHANISM};
use crate::trouble::{Reply, Trouble, odd};
use crate::wire::{Taker, Wire, put_short, put_text};
use mbase::crypto::{random_bytes, same_bytes};
use std::net::TcpStream;
use std::time::Duration;

/// Version 3.0 of the protocol.
const VERSION: i32 = 196_608;
/// So much is sent before the answers are read. With no end to it, both sides could wait for the other to read.
const BATCH: usize = 64 * 1024;
const PIECE: usize = 64 * 1024;

/// Each value is a text, or `None` for `NULL`.
pub type Rows = Vec<Vec<Option<String>>>;

pub struct Client {
    wire: Wire,
    /// Statements that were sent and whose end hasn't been read.
    open: usize,
    rows: Rows,
    /// What the last statement says that it was.
    tag: String,
}

/// Says goodbye, so that the server lets go of the locks at once.
impl Drop for Client {
    fn drop(&mut self) {
        self.wire.forget();
        let _ = self.wire.put(b'X', |_| {});
        let _ = self.wire.send();
    }
}

/// What one message means for who waits.
enum Heard {
    Done,
    Ready,
    CopyIn,
    Other,
}

impl Client {
    pub fn connect(place: &Place) -> Reply<Client> {
        if !place.address.ip().is_loopback() {
            return Err(Trouble::Lost(
                "without TLS only a server on this computer will do".to_string(),
            ));
        }
        let patience = Duration::from_secs(place.patience_secs.max(1));
        let stream = TcpStream::connect_timeout(&place.address, patience)?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(patience))?;
        stream.set_write_timeout(Some(patience))?;
        let mut client = Client {
            wire: Wire::new(stream),
            open: 0,
            rows: Vec::new(),
            tag: String::new(),
        };
        client.wire.put(0, |out| {
            out.extend_from_slice(&VERSION.to_be_bytes());
            for (name, value) in [
                ("user", place.user.as_str()),
                ("database", place.database.as_str()),
                ("client_encoding", "UTF8"),
                ("TimeZone", "UTC"),
                ("DateStyle", "ISO, YMD"),
                ("application_name", place.application.as_str()),
            ] {
                put_text(out, name);
                put_text(out, value);
            }
            out.push(0);
        })?;
        client.wire.send()?;
        client.log_in(&place.password)?;
        client.wait_ready()?;
        Ok(client)
    }

    /// The server has to prove itself too, so one that lets everybody in is refused.
    fn log_in(&mut self, password: &str) -> Reply<()> {
        let nonce = crate::to_base64(&random_bytes(18)?);
        let first = format!("n=,r={nonce}");
        let offer = self.demand(10)?;
        let mut offer = Taker::new(&offer);
        let mut is_offered = false;
        while !offer.rest().is_empty() {
            is_offered |= offer.text()? == MECHANISM;
        }
        if !is_offered {
            return Err(Trouble::Lost("the server has no SCRAM-SHA-256".to_string()));
        }
        let hello = format!("n,,{first}");
        self.wire.put(b'p', |out| {
            put_text(out, MECHANISM);
            let size = i32::try_from(hello.len()).unwrap_or(0);
            out.extend_from_slice(&size.to_be_bytes());
            out.extend_from_slice(hello.as_bytes());
        })?;
        self.wire.send()?;
        let challenge = self.demand(11)?;
        let challenge = std::str::from_utf8(&challenge).map_err(|_| odd("a challenge"))?;
        let proof = login::prove(password, &first, &nonce, challenge)?;
        self.wire
            .put(b'p', |out| out.extend_from_slice(proof.message.as_bytes()))?;
        self.wire.send()?;
        let answer = self.demand(12)?;
        if !same_bytes(&answer, proof.answer.as_bytes()) {
            return Err(Trouble::Lost(
                "the server doesn't know the password".to_string(),
            ));
        }
        self.demand(0).map(|_| ())
    }

    /// The next message about the login, which has to be of this kind.
    fn demand(&mut self, wanted: i32) -> Reply<Vec<u8>> {
        let (letter, part) = self.wire.next()?;
        let content = self.wire.content(part);
        match letter {
            b'E' => Err(refusal(content)),
            b'R' => {
                let mut content = Taker::new(content);
                if content.long()? != wanted {
                    return Err(Trouble::Lost(
                        "the server wants another login than SCRAM-SHA-256".to_string(),
                    ));
                }
                Ok(content.rest().to_vec())
            }
            _ => Err(odd("something else than a login")),
        }
    }

    /// Runs one or more statements without parameters. Never put a value into the text.
    pub fn simple(&mut self, sql: &str) -> Reply<Rows> {
        self.wire.put(b'Q', |out| put_text(out, sql))?;
        self.wire.send()?;
        self.wait_ready()?;
        Ok(std::mem::take(&mut self.rows))
    }

    /// Gives a statement a name. Like the next two it is only sent with `end`, or when much has come together.
    pub fn prepare(&mut self, name: &str, sql: &str) -> Reply<()> {
        self.wire.put(b'P', |out| {
            put_text(out, name);
            put_text(out, sql);
            put_short(out, 0);
        })
    }

    pub fn run(&mut self, name: &str, values: &[Option<String>]) -> Reply<()> {
        self.wire.put(b'B', |out| {
            put_text(out, "");
            put_text(out, name);
            put_short(out, 0);
            put_short(out, values.len());
            for value in values {
                let size = value.as_ref().map(|text| i32::try_from(text.len()));
                let size = size.map_or(-1, |size| size.unwrap_or(-1));
                out.extend_from_slice(&size.to_be_bytes());
                if let Some(text) = value {
                    out.extend_from_slice(text.as_bytes());
                }
            }
            put_short(out, 0);
        })?;
        self.wire.put(b'E', |out| {
            put_text(out, "");
            out.extend_from_slice(&0_i32.to_be_bytes());
        })?;
        self.open = self.open.saturating_add(1);
        if self.wire.waiting() < BATCH {
            return Ok(());
        }
        self.wire.put(b'H', |_| {})?;
        self.wire.send()?;
        while self.open > 0 {
            if let Err(trouble) = self.hear() {
                // The server skips everything up to here.
                if let Trouble::Refused { .. } = trouble {
                    self.wire.put(b'S', |_| {})?;
                    self.wire.send()?;
                    self.wait_ready()?;
                }
                return Err(trouble);
            }
        }
        Ok(())
    }

    pub fn once(&mut self, sql: &str, values: &[Option<String>]) -> Reply<()> {
        self.prepare("", sql)?;
        self.run("", values)
    }

    /// Waits until everything is done, and gives the rows and what the last statement was.
    pub fn end(&mut self) -> Reply<(Rows, String)> {
        self.wire.put(b'S', |_| {})?;
        self.wire.send()?;
        self.wait_ready()?;
        Ok((std::mem::take(&mut self.rows), self.tag.clone()))
    }

    /// `COPY … TO STDOUT`. Each call gets one or more lines.
    pub fn copy_out<F: FnMut(&[u8]) -> Reply<()>>(&mut self, sql: &str, mut take: F) -> Reply<()> {
        self.wire.put(b'Q', |out| put_text(out, sql))?;
        self.wire.send()?;
        let mut trouble = None;
        loop {
            let (letter, part) = self.wire.next()?;
            match letter {
                b'd' if trouble.is_none() => take(self.wire.content(part))?,
                b'E' => trouble = Some(refusal(self.wire.content(part))),
                b'Z' => return trouble.map_or(Ok(()), Err),
                _ => {}
            }
        }
    }

    /// `COPY … FROM STDIN`. `give` adds some lines each time, and nothing at the end.
    pub fn copy_in<F: FnMut(&mut Vec<u8>) -> Reply<()>>(
        &mut self,
        sql: &str,
        mut give: F,
    ) -> Reply<()> {
        self.wire.put(b'Q', |out| put_text(out, sql))?;
        self.wire.send()?;
        loop {
            match self.hear() {
                Ok(Heard::CopyIn) => break,
                Ok(Heard::Ready) => return Err(odd("no COPY")),
                Ok(_) => {}
                Err(trouble) => {
                    self.wait_ready()?;
                    return Err(trouble);
                }
            }
        }
        loop {
            let mut lines = Vec::new();
            while lines.len() < PIECE {
                let before = lines.len();
                give(&mut lines)?;
                if lines.len() == before {
                    break;
                }
            }
            if lines.is_empty() {
                break;
            }
            self.wire.put(b'd', |out| out.extend_from_slice(&lines))?;
            self.wire.send()?;
        }
        self.wire.put(b'c', |_| {})?;
        self.wire.send()?;
        self.wait_ready()
    }

    fn wait_ready(&mut self) -> Reply<()> {
        let mut trouble = None;
        loop {
            match self.hear() {
                Ok(Heard::Ready) => {
                    self.open = 0;
                    return trouble.map_or(Ok(()), Err);
                }
                Ok(_) => {}
                Err(refused @ Trouble::Refused { .. }) => {
                    self.rows.clear();
                    trouble = trouble.or(Some(refused));
                }
                Err(lost) => return Err(lost),
            }
        }
    }

    fn hear(&mut self) -> Reply<Heard> {
        let (letter, part) = self.wire.next()?;
        let content = self.wire.content(part);
        Ok(match letter {
            b'C' => {
                self.tag = Taker::new(content).text()?.to_string();
                self.open = self.open.saturating_sub(1);
                Heard::Done
            }
            b'D' => {
                let row = row(content)?;
                self.rows.push(row);
                Heard::Other
            }
            b'E' => return Err(refusal_or_end(content)),
            b'G' => Heard::CopyIn,
            b'Z' => Heard::Ready,
            // Parsed, bound, nothing to give, the shape of rows, a notice, a setting, the key to cancel.
            b'1' | b'2' | b'n' | b'T' | b'N' | b'S' | b'K' | b'I' => Heard::Other,
            _ => return Err(odd("an unknown message")),
        })
    }
}

fn row(content: &[u8]) -> Reply<Vec<Option<String>>> {
    let mut content = Taker::new(content);
    let mut row = Vec::new();
    for _ in 0..content.short()? {
        let size = content.long()?;
        row.push(match usize::try_from(size) {
            Ok(size) => {
                let bytes = content.take(size)?.to_vec();
                Some(String::from_utf8(bytes).map_err(|_| odd("a value that isn't UTF-8"))?)
            }
            Err(_) => None,
        });
    }
    Ok(row)
}

/// After a fatal error the server hangs up, and whether it had committed before nobody knows.
fn refusal_or_end(content: &[u8]) -> Trouble {
    let refusal = refusal(content);
    let is_end = content.starts_with(b"SFATAL\0") || content.starts_with(b"SPANIC\0");
    match refusal {
        Trouble::Refused { code, text } if is_end => Trouble::Lost(format!("{text} ({code})")),
        other => other,
    }
}

fn refusal(content: &[u8]) -> Trouble {
    let (mut code, mut text) = (String::new(), String::new());
    let mut content = Taker::new(content);
    while let Ok([kind]) = content.take(1) {
        let Ok(words) = content.text() else {
            break;
        };
        match kind {
            b'C' => code = words.to_string(),
            b'M' => text = words.to_string(),
            _ => {}
        }
    }
    Trouble::Refused { code, text }
}
