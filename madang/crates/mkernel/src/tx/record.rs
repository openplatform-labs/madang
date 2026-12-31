//! Whether this is still the ledger that a connector has worked with. If an old backup was put back, what the connector has
//! sent since would wait here once more, so the connection stops and a person decides.

use super::Tx;
use super::outbox::carried;
use crate::def::rules::Access;
use crate::domain::{Domain, field};
use crate::vals;
use crate::value::Value;
use mbase::crypto::same_bytes;
use mbase::{Error, Res};

const MODEL: &str = "ir.connection";
const OUTBOX: &str = "mail.outbox";
const GONE_BACK: &str =
    "마당이 옛 백업으로 되돌아간 것 같습니다. 연결 프로그램이 마지막으로 한 일이 여기에 없습니다.";
const LOST_RECORD: &str =
    "연결 프로그램이 자기의 기록을 잃었습니다. 무엇을 이미 보냈는지 견줄 수 없습니다.";
const DOUBT: &str = "옛 백업으로 되돌아가, 이미 갔는지 알 수 없습니다.";
/// How many lines of the comparison go into the history.
const MOST_LINES: usize = 50;

/// What a connector has written down of its own work before it went on, and says each time that it comes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Record {
    /// The last parcel that it was given.
    pub out: Option<Sent>,
    /// The task and the key of the last thing that was taken from it.
    pub received: Option<(String, String)>,
}

/// A parcel by its number, its mark and which try it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    pub no: i64,
    pub mark: String,
    pub attempt: i64,
}

impl Sent {
    fn text(&self) -> String {
        format!("{} {} {}", self.no, self.attempt, self.mark)
    }
}

impl Tx<'_> {
    /// Compares what the connector says with what is here. Gives why the connection has stopped, if it has, now or before.
    /// The caller must save that and do nothing else for the connector. `is_carrying`: it asks for parcels or tells of
    /// them. Only then a record without a parcel counts as lost, since what it brings may overtake its first parcel.
    pub fn check_record(
        &mut self,
        connection: i64,
        record: &Record,
        is_carrying: bool,
    ) -> Res<Option<String>> {
        self.check_carrier(connection)?;
        if let Some(why) = self.stopped(connection)? {
            return Ok(Some(why));
        }
        let has_record = self.sudo(|tx| tx.flag(MODEL, connection, "keeps_record"))?;
        let is_out_known = match &record.out {
            Some(sent) => self.knows_sent(connection, sent)?,
            None => !has_record || !is_carrying,
        };
        let is_in_known = match &record.received {
            Some((task, key)) => self.knows_received(connection, task, key)?,
            None => true,
        };
        if is_out_known && is_in_known {
            if record.out.is_some() && !has_record {
                self.op(|tx| tx.sudo(|tx| tx.set(MODEL, connection, "keeps_record", true)))?;
            }
            return Ok(None);
        }
        let why = if record.out.is_none() && is_in_known {
            LOST_RECORD
        } else {
            GONE_BACK
        };
        self.stop(connection, record, why)?;
        Ok(Some(why.to_string()))
    }

    /// Of a stopped connection: these have gone, says the connector's own list. Gives how many of them are not here.
    pub fn compare_sent(&mut self, connection: i64, sent: &[(i64, String)]) -> Res<usize> {
        self.check_carrier(connection)?;
        if self.stopped(connection)?.is_none() {
            return Err(Error::Invalid(
                "멈추지 않은 연결은 견주지 않습니다.".to_string(),
            ));
        }
        let company = self.company;
        self.op(|tx| {
            tx.sudo(|tx| {
                let (mut lines, mut missing) = (Vec::new(), 0_usize);
                for (no, mark) in sent {
                    let own = field("id").eq(*no).and(field("company_id").eq(company));
                    let is_same = match tx.find(OUTBOX, own)? {
                        Some(no) => {
                            let known = tx.text(OUTBOX, no, "mark")?;
                            same_bytes(known.as_bytes(), mark.as_bytes())
                        }
                        None => false,
                    };
                    if !is_same {
                        missing = missing.saturating_add(1);
                    } else if tx.text(OUTBOX, *no, "state")? != "sent" {
                        tx.set(OUTBOX, *no, "state", "sent")?;
                        lines.push(tx.about_parcel(*no)?);
                    }
                }
                let is_first = tx.datetime(MODEL, connection, "compared")?.is_none();
                if is_first || !lines.is_empty() {
                    let text = told(&lines, missing);
                    tx.post(MODEL, connection, &text)?;
                    let now = tx.now;
                    tx.set(MODEL, connection, "compared", now)?;
                }
                Ok(missing)
            })
        })
    }

    /// Lets a stopped connection work again. What may have gone already still waits for a person.
    pub fn reopen_connection(&mut self, connection: i64) -> Res<()> {
        if !self.may_record(MODEL, connection, Access::Update)? {
            return Err(Error::Access("이 연결을 열 권한이 없습니다.".to_string()));
        }
        if self.stopped(connection)?.is_none() {
            return Err(Error::Invalid("멈추지 않은 연결입니다.".to_string()));
        }
        let vals = vals! {
            "stopped" => Value::Null,
            "stop_reason" => "",
            "compared" => Value::Null,
            "keeps_record" => false,
        };
        self.op(|tx| tx.sudo(|tx| tx.write(MODEL, &[connection], vals)))
    }

    /// For the first start with a backup that was put back: no token opens anything any more, since the backup also has those
    /// that were ended after it, and nothing goes out by itself. Gives how many connections had a token.
    pub fn close_connections(&mut self) -> Res<usize> {
        if !self.sudo {
            return Err(Error::Access(
                "모든 연결을 닫을 권한이 없습니다.".to_string(),
            ));
        }
        let mut count = 0_usize;
        for connection in self.search(MODEL, every(field("token_made").is_set()))? {
            self.drop_token(connection)?;
            self.post(
                MODEL,
                connection,
                "백업을 되돌려 토큰을 없앴습니다. 새로 만들어 연결 프로그램에 넣으십시오.",
            )?;
            count = count.saturating_add(1);
        }
        self.doubt_messages(Domain::All)?;
        self.end_open_drafts()?;
        Ok(count)
    }

    /// A connection that writes drafts carries nothing, and nobody who has its token can make it.
    fn check_carrier(&mut self, connection: i64) -> Res<()> {
        self.check_own(connection)?;
        if self.is_drafter(connection)? {
            return Err(Error::Access(
                "초안을 쓰는 연결은 다른 일을 하지 못합니다.".to_string(),
            ));
        }
        Ok(())
    }

    /// Why the connection has stopped.
    pub(super) fn stopped(&mut self, connection: i64) -> Res<Option<String>> {
        self.sudo(|tx| {
            if tx.datetime(MODEL, connection, "stopped")?.is_none() {
                return Ok(None);
            }
            Ok(Some(tx.text(MODEL, connection, "stop_reason")?))
        })
    }

    /// Remembered with the connection too, since the message goes when its document is deleted.
    pub(super) fn note_given(&mut self, connection: i64, sent: &Sent) -> Res<()> {
        let text = sent.text();
        self.op(|tx| tx.sudo(|tx| tx.set(MODEL, connection, "last_out", text)))
    }

    fn knows_sent(&mut self, connection: i64, sent: &Sent) -> Res<bool> {
        self.sudo(|tx| {
            let text = sent.text();
            for name in ["last_out", "accepted_out"] {
                if tx.text(MODEL, connection, name)? == text {
                    return Ok(true);
                }
            }
            let Some(no) = tx.find(OUTBOX, field("id").eq(sent.no))? else {
                return Ok(false);
            };
            let mark = tx.text(OUTBOX, no, "mark")?;
            let tries = tx.int(OUTBOX, no, "tries")?;
            let is_own = tx.link(OUTBOX, no, "connection_id")? == Some(connection);
            // It may have been in the queue before the backup, and given to the connector after it.
            Ok(same_bytes(mark.as_bytes(), sent.mark.as_bytes())
                && (tries > sent.attempt || (tries == sent.attempt && is_own)))
        })
    }

    fn knows_received(&mut self, connection: i64, task: &str, key: &str) -> Res<bool> {
        self.sudo(|tx| {
            if tx.text(MODEL, connection, "accepted_in")? == format!("{task} {key}") {
                return Ok(true);
            }
            let own = field("key")
                .eq(key)
                .and(field("connection_id").eq(connection))
                .and(field("task").eq(task));
            Ok(tx.find("mail.inbox", own)?.is_some())
        })
    }

    fn stop(&mut self, connection: i64, record: &Record, why: &str) -> Res<()> {
        let own = carried(self.tasks_of(connection, "send/")?);
        let (now, company) = (self.now, self.company);
        // Once an administrator has looked at it, the same record is no reason to stop again.
        let received = record.received.as_ref();
        let vals = vals! {
            "stopped" => now,
            "stop_reason" => why,
            "compared" => Value::Null,
            "accepted_out" => record.out.as_ref().map(Sent::text).unwrap_or_default(),
            "accepted_in" => received.map(|(task, key)| format!("{task} {key}")).unwrap_or_default(),
        };
        self.op(|tx| {
            tx.sudo(|tx| {
                tx.write(MODEL, &[connection], vals)?;
                tx.post(MODEL, connection, &format!("연결을 멈췄습니다. {why}"))?;
                tx.doubt_messages(own.and(field("company_id").eq(company)))
            })
        })
    }

    /// Nothing of this goes by itself any more.
    fn doubt_messages(&mut self, which: Domain) -> Res<()> {
        let open = field("state").is_in(["waiting", "taken"].map(Value::from).to_vec());
        let open = self.search(OUTBOX, open.and(which))?;
        if open.is_empty() {
            return Ok(());
        }
        let vals = vals! { "state" => "unsure", "reason" => DOUBT };
        self.write(OUTBOX, &open, vals)
    }

    /// Without a word of what was written.
    fn about_parcel(&mut self, no: i64) -> Res<String> {
        let Some(message) = self.link(OUTBOX, no, "message_id")? else {
            return Ok(format!("발신 {no}: 채팅 알림"));
        };
        let model = self.text("mail.message", message, "model")?;
        let id = self.int("mail.message", message, "res_id")?;
        let label = match self.reg.model(&model) {
            Ok(known) => known.label.clone(),
            Err(_) => model,
        };
        Ok(format!("발신 {no}: {label} #{id}"))
    }
}

/// Also those that are stored away.
fn every(domain: Domain) -> Domain {
    domain.and(field("active").is_in(vec![Value::from(true), Value::from(false)]))
}

fn told(lines: &[String], missing: usize) -> String {
    let mut text = format!(
        "연결 프로그램의 기록과 견주었습니다. 이미 간 것 {}건을 '보냈음'으로 바꿨습니다.",
        lines.len()
    );
    if missing > 0 {
        text.push_str(&format!(
            " 바깥으로 갔지만 여기에는 없는 것이 {missing}건입니다. 백업 뒤에 쓴 것이거나 오래되어 지운 채팅 알림이라 되살릴 수 없습니다."
        ));
    }
    for line in lines.iter().take(MOST_LINES) {
        text.push_str(&format!("\n{line}"));
    }
    if lines.len() > MOST_LINES {
        text.push_str(&format!("\n… 모두 {}건", lines.len()));
    }
    text
}
