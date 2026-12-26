//! The frame around every screen: rail, command line, user, short messages.
//!
//! Owner: shell side.

pub mod command;
pub mod errors;
pub mod home;
pub mod login;
pub mod rail;

use crate::a2ui::{AppShell, At, SurfaceId, Ui};
use crate::ask::Ask;
use crate::place::Place;
use crate::reply::Reply;
use crate::{act, paths};
use mbase::Res;
use mkernel::{Access, Domain, FieldDef, Kind, Tx};

/// The id of "오늘" on the rail, for `Page::active`.
pub const TODAY: &str = "today";

const USERS: &str = "res.users";
pub const COMPANY: &str = "res.company";

/// The frame with the home screen in it. If the home screen fails, the frame still comes, so the user can go elsewhere.
pub fn start(ask: &Ask, tx: &mut Tx, reply: &mut Reply) -> Res<()> {
    frame(ask, tx, reply)?;
    let mut inner = Reply::new();
    match tx.attempt(|tx| home::show(ask, tx, &mut inner)) {
        Ok(()) => reply.take_page(inner),
        Err(error) => reply.page(errors::page(&Place::Home, &error)),
    }
    Ok(())
}

fn frame(ask: &Ask, tx: &mut Tx, reply: &mut Reply) -> Res<()> {
    let mut ui = Ui::new();
    let company = company_name(tx)?;
    let company = ui.put(paths::company(), company);
    let letterhead = letterhead(ask, tx)?;
    let letterhead = ui.put(paths::letterhead(), letterhead);
    let name = user_name(tx)?;
    let name = ui.put(paths::user(), name);
    let account = own_account(ask, tx)?;
    let account = ui.put(paths::account(), account);
    let url = elsewhere(ask, tx)?;
    let url = ui.put(paths::elsewhere(), url);
    let label = ask.views.elsewhere.as_ref().map(|it| it.label.as_str());
    let items = rail::items(ask, tx)?;
    let items = ui.put(paths::rail(), items);
    let location = ui.put(paths::location(), Place::Home.location());
    let shell = AppShell::new(
        company,
        name,
        items,
        location,
        act::command(),
        act::logout(),
    )
    .account(account)
    .elsewhere(url)
    .elsewhere_label(label.unwrap_or(""))
    .letterhead(letterhead)
    .active(ui.put(paths::active(), TODAY.to_string()))
    .title(ui.put(paths::tab_title(), String::new()))
    .notice(At::new(paths::shell_notice().path()));
    reply.shell(ui.surface(SurfaceId::Shell, shell));
    Ok(())
}

/// Brings what others or the user may have changed meanwhile.
pub fn renew(ask: &Ask, tx: &mut Tx, reply: &mut Reply) -> Res<()> {
    let company = company_name(tx)?;
    reply.set_shell(&paths::company(), &company);
    let letterhead = letterhead(ask, tx)?;
    reply.set_shell(&paths::letterhead(), &letterhead);
    reply.rail(rail::items(ask, tx)?);
    Ok(())
}

/// Everybody may print whose paper it is.
fn letterhead(ask: &Ask, tx: &mut Tx) -> Res<String> {
    match ask.views.letterhead {
        Some(lines) if tx.company().is_some() => tx.sudo(lines),
        _ => Ok(String::new()),
    }
}

/// The user may read the names on the frame, whatever the rules for companies and users say.
pub fn company_name(tx: &mut Tx) -> Res<String> {
    match tx.company() {
        Some(company) => tx.sudo(|tx| tx.label(COMPANY, company)),
        None => Ok(String::new()),
    }
}

/// Where there is one company, everybody knows which one it is.
pub fn is_only_company(tx: &mut Tx, field: &FieldDef) -> Res<bool> {
    match &field.kind {
        Kind::One { to } if to == COMPANY => Ok(tx.sudo(|tx| tx.count(COMPANY, Domain::All))? == 1),
        _ => Ok(false),
    }
}

/// Where users change their own password. Empty without such a screen.
pub fn own_account(ask: &Ask, tx: &mut Tx) -> Res<String> {
    let user = tx.uid();
    if ask.views.form(USERS).is_err() || !tx.may_record(USERS, user, Access::Read)? {
        return Ok(String::new());
    }
    Ok(Place::form(USERS, Some(user)).location())
}

/// The address of the other channel. Empty for those who couldn't enter the administration.
pub fn elsewhere(ask: &Ask, tx: &mut Tx) -> Res<String> {
    let user = tx.uid();
    match &ask.views.elsewhere {
        Some(other) if tx.is_admin(user)? => Ok(other.url.clone()),
        _ => Ok(String::new()),
    }
}

pub fn user_name(tx: &mut Tx) -> Res<String> {
    let user = tx.uid();
    tx.sudo(|tx| tx.label(USERS, user))
}
