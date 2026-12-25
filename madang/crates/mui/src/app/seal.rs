//! A session ends when what it was opened with is no longer true: the password was changed, or the user archived. So each
//! session keeps a seal of the password, and every request compares it.

use mbase::Res;
use mbase::crypto::{sha256, to_hex};
use mkernel::{Ctx, Db};

/// `hash` is `res.users.password`. Its hash is enough to notice a change.
pub(super) fn seal(hash: &str) -> String {
    to_hex(&sha256(hash.as_bytes()))
}

/// The seal of this user now. `None` if the user can't work any more.
pub(super) fn current(db: &mut Db, user: i64) -> Res<Option<String>> {
    db.run(&Ctx::system(), |tx| {
        if !tx.exists("res.users", user)? || !tx.flag("res.users", user, "active")? {
            return Ok(None);
        }
        Ok(Some(seal(&tx.text("res.users", user, "password")?)))
    })
}
