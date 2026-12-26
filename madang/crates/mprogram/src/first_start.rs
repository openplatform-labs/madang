//! The password of the administrator. `app_base` makes the first company and the administrator, but nobody can log in
//! without one.

use crate::program::Demo;
use app_base::{SYSTEM, user};
use mbase::crypto::{random_bytes, to_hex};
use mbase::platform::log;
use mbase::{Error, Res};
use mkernel::{Ctx, Tx, field, vals};
use mui::App;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

/// The file in the data folder with a password that the program has made up.
pub const FILE: &str = "admin-password";
const ADMIN: &str = "base.admin";
const RANDOM_BYTES: usize = 12;

/// Does nothing if the administrator has a password, which comes last and so shows that a first start is complete.
/// `chosen` is that password, or a random one goes into `FILE`. The people of the demo get the same one, so that whoever
/// tries the program out can sit down at the desk of each. `demo` is given if somebody asked for one.
pub fn prepare(app: &App, folder: &Path, chosen: Option<&str>, demo: Option<Demo>) -> Res<()> {
    if has_password(app)? {
        if chosen.is_some() || demo.is_some() {
            log(
                "info",
                "there is data already, so MADANG_ADMIN_PASSWORD and --demo are ignored",
            );
        }
        return Ok(());
    }
    if let Some(demo) = demo {
        app.run(&Ctx::system(), demo)?;
    }
    let made_up;
    let (password, whereabouts) = match chosen {
        Some(password) => (password, "from MADANG_ADMIN_PASSWORD".to_string()),
        None => {
            made_up = make_up(folder)?;
            (made_up.as_str(), whereabouts(folder))
        }
    };
    let hash = app.hash(password)?;
    if demo.is_some() {
        app.run(&Ctx::system(), |tx| let_in(tx, &hash))?;
    }
    let login = give(app, &hash)?;
    log(
        "info",
        &format!("first start: log in as {login} with the password {whereabouts}"),
    );
    Ok(())
}

/// Everybody but the administrator, who comes last, and the program's own account, which never logs in.
fn let_in(tx: &mut Tx, hash: &str) -> Res<()> {
    let admin = tx.xid(ADMIN)?;
    let is_other = field("id")
        .ne(admin)
        .and(field("login").ne(user::SYSTEM_LOGIN));
    let others = tx.search(user::MODEL, is_other)?;
    tx.write(user::MODEL, &others, vals! { "password" => hash })
}

/// For an administrator who has forgotten his. He may have archived himself or have lost his rights as well: whoever can
/// write to the data folder is let in again.
pub fn replace(app: &App, folder: &Path) -> Res<()> {
    let password = make_up(folder)?;
    let login = give(app, &app.hash(&password)?)?;
    let whereabouts = whereabouts(folder);
    log(
        "info",
        &format!("log in as {login} with the new password {whereabouts}"),
    );
    Ok(())
}

fn has_password(app: &App) -> Res<bool> {
    app.run(&Ctx::system(), |tx| {
        let admin = tx.xid(ADMIN)?;
        Ok(!tx.text(user::MODEL, admin, "password")?.is_empty())
    })
}

fn whereabouts(folder: &Path) -> String {
    let path = folder.join(FILE);
    format!("in {}", path.as_path().display())
}

/// A random password. It is written to its file before it counts: if the program ends in between, the next one replaces
/// the file. The other way round nobody would know the password.
fn make_up(folder: &Path) -> Res<String> {
    let password = to_hex(&random_bytes(RANDOM_BYTES)?);
    write_private(folder.join(FILE).as_path(), &password)?;
    Ok(password)
}

/// Returns the name to log in with.
fn give(app: &App, hash: &str) -> Res<String> {
    app.run(&Ctx::system(), |tx| {
        let admin = tx.xid(ADMIN)?;
        let vals = vals! { "password" => hash, "active" => true };
        tx.write(user::MODEL, &[admin], vals)?;
        user::add_groups(tx, admin, &[SYSTEM])?;
        tx.text(user::MODEL, admin, "login")
    })
}

/// Never into a file that is there already, since others might be able to read it or have it open.
fn write_private(path: &Path, text: &str) -> Res<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(Error::from(error)),
        _ => {}
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(text.as_bytes())?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    if let Some(folder) = path.parent() {
        File::open(folder)?.sync_all()?;
    }
    Ok(())
}
