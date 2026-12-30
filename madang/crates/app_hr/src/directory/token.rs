//! What the program that reads a directory shows instead of a login. It opens the synchronization of one directory and
//! nothing else. Only its hash is kept, so it can be read once: on the screen of whoever made it.

use super::receive::forget_unfinished;
use super::run::of_admin;
use super::{MODEL, RIGHT, RUN};
use crate::employee::only_one;
use mbase::crypto::{from_hex, random_bytes, same_bytes, sha256, to_hex};
use mbase::{Error, Res};
use mkernel::*;

/// The dialog that shows a new one.
pub(super) const DIALOG: &str = "hr.token";
const BYTES: usize = 32;
/// So that people and programs that look for secrets in files know it for one.
const START: &str = "madang";

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .field(
            "token_hash",
            text("토큰의 해시").groups(&[]).readonly().no_copy(),
        )
        .field(
            "token_made",
            datetime("토큰을 만든 때").readonly().no_copy(),
        )
        .action(
            of_admin(Action::new("new_token", "토큰 만들기", make))
                .visible_when(field("token_made").is_empty()),
        )
        .action(
            of_admin(Action::new("renew_token", "토큰 새로 만들기", make))
                .visible_when(field("token_made").is_set())
                .ask("토큰을 새로 만들까요? 지금 쓰는 토큰은 바로 끊깁니다."),
        )
        .action(
            of_admin(Action::new("drop_token", "토큰 없애기", remove))
                .visible_when(field("token_made").is_set())
                .ask("토큰을 없앨까요? 연결 프로그램이 더는 사원을 보내지 못합니다."),
        )
        .action(of_admin(Action::new("keep_token", "적어 두었습니다", kept)))
        .done()
}

fn make(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let directory = only_one(ids)?;
    let token = format!("{START}_{directory}_{}", to_hex(&random_bytes(BYTES)?));
    let now = tx.now();
    let words = if tx.text(MODEL, directory, "token_hash")?.is_empty() {
        "토큰을 만들었습니다."
    } else {
        "토큰을 새로 만들었습니다. 앞의 토큰은 끊겼습니다."
    };
    let vals = vals! { "token_hash" => hash(&token), "token_made" => now };
    tx.write(MODEL, &[directory], vals)?;
    // What was being sent with the old one must not be ended with the new one.
    forget_unfinished(tx, directory)?;
    tx.post(MODEL, directory, words)?;
    Ok(Outcome::Dialog {
        name: DIALOG.to_string(),
        args: vals! { "token" => token },
    })
}

fn remove(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let directory = only_one(ids)?;
    let vals = vals! { "token_hash" => "", "token_made" => Value::Null };
    tx.write(MODEL, &[directory], vals)?;
    forget_unfinished(tx, directory)?;
    tx.post(MODEL, directory, "토큰을 없앴습니다.")?;
    Ok(Outcome::Notice("토큰을 없앴습니다.".to_string()))
}

/// All of them, for the first start with a backup that was put back: it also has those that were ended after it. Gives how
/// many there were.
pub fn drop_tokens(tx: &mut Tx) -> Res<usize> {
    if !tx.is_sudo() {
        return Err(Error::Access("토큰을 없앨 권한이 없습니다.".to_string()));
    }
    if !tx.registry().has_model(MODEL) {
        return Ok(0);
    }
    let found = tx.search(MODEL, field("token_made").is_set())?;
    for directory in &found {
        remove(tx, &[*directory], &Vals::new())?;
    }
    Ok(found.len())
}

/// The button of the dialog. There is nothing left to do.
fn kept(_: &mut Tx, _: &[i64], _: &Vals) -> Res<Outcome> {
    Ok(Outcome::Done)
}

fn hash(token: &str) -> String {
    to_hex(&sha256(token.as_bytes()))
}

/// The directory that a token claims to be for. Whoever guesses tokens of one is slowed down for that one.
pub fn claimed(token: &str) -> Option<i64> {
    let mut parts = token.split('_');
    let (Some(START), Some(directory), Some(_), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    directory.parse().ok()
}

/// Whether this is the token of the directory.
pub fn opens(tx: &mut Tx, directory: i64, token: &str) -> Res<bool> {
    tx.sudo(|tx| {
        if !tx.exists(MODEL, directory)? {
            return Ok(false);
        }
        let known = tx.text(MODEL, directory, "token_hash")?;
        if known.is_empty() {
            return Ok(false);
        }
        Ok(same_bytes(&from_hex(&known)?, &sha256(token.as_bytes())))
    })
}

/// The groups of the directory that matter here, by their id: the one that gives accounts, and those that give rights.
pub fn groups(tx: &mut Tx, directory: i64) -> Res<Vec<String>> {
    tx.sudo(|tx| {
        let mut groups = vec![tx.text(MODEL, directory, "account_group")?];
        for right in tx.search(RIGHT, field("directory_id").eq(directory))? {
            let key = tx.text(RIGHT, right, "key")?;
            if !groups.contains(&key) {
                groups.push(key);
            }
        }
        Ok(groups)
    })
}

/// Whether this directory is sending this run. Of others it learns nothing, not even that they are there.
pub fn sends(tx: &mut Tx, directory: i64, run: i64) -> Res<bool> {
    tx.sudo(|tx| {
        let own = field("id")
            .eq(run)
            .and(field("directory_id").eq(directory))
            .and(field("state").eq("receiving"));
        Ok(tx.find(RUN, own)?.is_some())
    })
}
