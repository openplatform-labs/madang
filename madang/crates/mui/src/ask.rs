use crate::desk::Desk;
use crate::password::Secrets;
use crate::place::Place;
use crate::views::Views;
use mbase::Json;

/// What a handler knows about the request besides the database. Every handler is a
/// `fn(&Ask, &mut Tx, &mut Reply, ..) -> Res<()>` and runs in a transaction with the rights of the user.
#[derive(Debug)]
pub struct Ask<'a> {
    pub views: &'a Views,
    /// The number of the request.
    pub rid: &'a str,
    /// The screen on which it happened, with what the user has chosen on it by now.
    pub here: Place,
    /// The data model of `main` if it sends one, which forms do. `Null` otherwise. Everything in it is untrusted.
    pub main: &'a Json,
    pub dialog: &'a Json,
    pub desk: Desk<'a>,
    /// The hashes of the new passwords in the dialog, made before the database was locked.
    pub secrets: &'a Secrets,
}
