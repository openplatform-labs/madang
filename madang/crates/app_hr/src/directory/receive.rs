//! What a program that reads a directory calls, in this order: `begin`, `take` for every part, and `finish`. Nobody is
//! changed before the last one, and a part that comes twice counts once.

use super::plan::{Person, Received, TEXTS, Texts, plan};
use super::run::{self, End};
use super::{MODEL, PART, RUN, office};
use crate::refuse;
use mbase::{Error, Json, Res};
use mkernel::*;
use std::collections::BTreeSet;

/// The longest text that a person in the directory may have. More is a mistake.
const LONGEST: usize = 200;

/// So many people or groups at most in one part.
const MOST: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `{"id", "login", "active", "name"?, "code"?, "title"?, "email"?, "phone"?, "department"?, "company"?, "manager"?}`.
    /// What isn't there was not read and stays as it is. An empty text empties the field.
    People,
    /// `{"id", "members": [..]}`, also with those who are in it through another group.
    Groups,
}

impl Kind {
    fn code(self) -> &'static str {
        match self {
            Kind::People => "people",
            Kind::Groups => "groups",
        }
    }
}

/// Starts a synchronization and gives its number. One that never came to its end goes away.
pub fn begin(tx: &mut Tx, directory: i64) -> Res<i64> {
    tx.sudo(|tx| {
        if !tx.exists(MODEL, directory)? {
            return Err(refuse("그런 연결이 없습니다."));
        }
        forget_unfinished(tx, directory)?;
        let now = tx.now();
        let name = now.korean_in(tx.zone());
        let vals = vals! { "name" => name, "directory_id" => directory, "started" => now };
        tx.create(RUN, vals)
    })
}

/// What was never sent to its end, of this directory. Its parts go with it.
pub(super) fn forget_unfinished(tx: &mut Tx, directory: i64) -> Res<()> {
    let lost = field("directory_id")
        .eq(directory)
        .and(field("state").eq("receiving"));
    let lost = tx.search(RUN, lost)?;
    tx.delete(RUN, &lost)
}

/// Keeps a part. The numbers start anywhere, but each kind has its own.
pub fn take(tx: &mut Tx, run: i64, kind: Kind, number: i64, rows: &Json) -> Res<()> {
    tx.sudo(|tx| {
        must_receive(tx, run)?;
        let list = rows.as_arr().ok_or_else(|| refuse("목록이 아닙니다."))?;
        if list.len() > MOST {
            return Err(refuse(&format!("한 번에 {MOST}개까지 보낼 수 있습니다.")));
        }
        for row in list {
            match kind {
                Kind::People => {
                    person(row)?;
                }
                Kind::Groups => {
                    group(row)?;
                }
            }
        }
        let same = field("run_id")
            .eq(run)
            .and(field("kind").eq(kind.code()))
            .and(field("number").eq(number));
        let same = tx.search(PART, same)?;
        tx.delete(PART, &same)?;
        let vals = vals! {
            "run_id" => run,
            "kind" => kind.code(),
            "number" => number,
            "body" => rows.to_string(),
        };
        tx.create(PART, vals)?;
        Ok(())
    })
}

/// Compares, and changes what is safe to change. The two numbers are what the sender believes to have sent: if they are
/// others than what came, nothing is done.
pub fn finish(tx: &mut Tx, run: i64, people: usize, groups: usize) -> Res<End> {
    tx.sudo(|tx| {
        must_receive(tx, run)?;
        match whole(tx, run, people, groups)? {
            Ok(received) => run::decide(tx, run, &received),
            Err(reason) => {
                tx.delete(RUN, &[run])?;
                Ok(End::Broken(reason))
            }
        }
    })
}

/// Tells what `finish` would do, a line for each person, and forgets what was sent.
pub fn preview(tx: &mut Tx, run: i64, people: usize, groups: usize) -> Res<Vec<String>> {
    tx.sudo(|tx| {
        must_receive(tx, run)?;
        let lines = match whole(tx, run, people, groups)? {
            Ok(received) => {
                let directory = run::directory_of(tx, run)?;
                let plan = plan(&office::read(tx, directory)?, &received);
                let stops = plan.stops.iter().map(|stop| stop.reason.clone());
                let mut lines: Vec<String> = stops.collect();
                for step in plan.steps {
                    let all = [step.words, step.reasons].concat();
                    if !all.is_empty() {
                        lines.push(format!("{}: {}", step.name, all.join(", ")));
                    }
                }
                lines
            }
            Err(reason) => vec![reason],
        };
        tx.delete(RUN, &[run])?;
        Ok(lines)
    })
}

fn must_receive(tx: &mut Tx, run: i64) -> Res<()> {
    if tx.exists(RUN, run)? && tx.text(RUN, run, "state")? == "receiving" {
        return Ok(());
    }
    Err(refuse(
        "받고 있는 동기화가 아닙니다. 처음부터 다시 보내십시오.",
    ))
}

/// Everything that was sent, or why it can't be used.
fn whole(
    tx: &mut Tx,
    run: i64,
    people: usize,
    groups: usize,
) -> Res<std::result::Result<Received, String>> {
    let received = match read(tx, run) {
        Ok(received) => received,
        Err(Error::Invalid(reason)) => return Ok(Err(reason)),
        Err(error) => return Err(error),
    };
    let came = (received.people.len(), received.groups.len());
    if came != (people, groups) {
        return Ok(Err(format!(
            "보냈다는 수와 온 수가 다릅니다. 사람 {people}명 가운데 {}명, 그룹 {groups}개 가운데 {}개가 왔습니다.",
            came.0, came.1
        )));
    }
    Ok(Ok(received))
}

pub(super) fn read(tx: &mut Tx, run: i64) -> Res<Received> {
    let mut received = Received::default();
    for part in tx.search(PART, field("run_id").eq(run))? {
        let is_people = tx.text(PART, part, "kind")? == Kind::People.code();
        let rows = Json::parse(&tx.text(PART, part, "body")?)?;
        for row in rows.as_arr().unwrap_or(&[]) {
            let is_new = if is_people {
                let (key, person) = person(row)?;
                received.people.insert(key, person).is_none()
            } else {
                let (key, members) = group(row)?;
                received.groups.insert(key, members).is_none()
            };
            if !is_new {
                return Err(refuse("같은 ID가 두 번 왔습니다."));
            }
        }
    }
    Ok(received)
}

fn person(row: &Json) -> Res<(String, Person)> {
    let mut texts = Texts::new();
    for (name, _) in TEXTS {
        if let Some(value) = maybe(row, name)? {
            texts.insert(name.to_string(), value);
        }
    }
    let person = Person {
        // The directory doesn't tell capitals from small letters, and this program does.
        login: maybe(row, "login")?.unwrap_or_default().to_lowercase(),
        is_active: row.bool("active")?,
        texts,
        department: maybe(row, "department")?,
        company: maybe(row, "company")?,
        boss: maybe(row, "manager")?,
    };
    Ok((key(row)?, person))
}

fn group(row: &Json) -> Res<(String, BTreeSet<String>)> {
    let mut members = BTreeSet::new();
    for member in row.arr("members")? {
        let member = member.as_str().ok_or_else(|| wrong("members"))?;
        members.insert(clean("members", member)?);
    }
    Ok((key(row)?, members))
}

fn key(row: &Json) -> Res<String> {
    let key = maybe(row, "id")?.unwrap_or_default();
    if key.is_empty() {
        return Err(wrong("id"));
    }
    Ok(key)
}

/// Nothing if it isn't there, or is `null`.
fn maybe(row: &Json, name: &str) -> Res<Option<String>> {
    match row.get(name) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Str(text)) => Ok(Some(clean(name, text)?)),
        Some(_) => Err(wrong(name)),
    }
}

/// On one line, and without what a screen would not show.
fn clean(name: &str, text: &str) -> Res<String> {
    let text: String = text
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !c.is_control() && !is_turning(*c))
        .collect();
    let text = text.trim();
    if text.chars().count() > LONGEST {
        return Err(refuse(&format!(
            "'{name}'이(가) {LONGEST}자보다 긴 것이 있습니다."
        )));
    }
    Ok(text.to_string())
}

/// Characters that change the direction of the text around them, so that a name reads as another one.
fn is_turning(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

fn wrong(name: &str) -> Error {
    refuse(&format!("받은 자료의 '{name}'을(를) 읽을 수 없습니다."))
}
