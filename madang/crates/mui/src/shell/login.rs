//! The login screen, and the dialog for a session that has ended while a screen was open.

use super::{elsewhere, own_account, user_name};
use crate::a2ui::{At, Dialog, DialogSize, LoginCard, Message, Surface, SurfaceId, Tone, Ui};
use crate::ask::Ask;
use crate::reply::Reply;
use crate::{act, paths};
use mbase::Res;
use mkernel::Tx;

pub const WRONG: &str = "계정이나 비밀번호가 맞지 않습니다.";
pub const ENDED: &str = "로그인이 끝났습니다. 다시 로그인하십시오.";

/// Instead of everything that is on the screen.
pub fn page(company: &str) -> Vec<Message> {
    let mut ui = Ui::new();
    let company = ui.put(paths::company(), company.to_string());
    let error = ui.put(paths::notice(), String::new());
    let card = LoginCard::new(act::login()).company(company).error(error);
    vec![
        Message::delete(SurfaceId::Dialog),
        Message::delete(SurfaceId::Shell),
        Message::delete(SurfaceId::Main),
        Message::create(ui.surface(SurfaceId::Main, card)),
    ]
}

/// Above the screen, which stays as it is with everything that was typed.
pub fn dialog(company: &str) -> Vec<Message> {
    vec![
        Message::delete(SurfaceId::Dialog),
        Message::create(dialog_surface(company)),
    ]
}

fn dialog_surface(company: &str) -> Surface {
    let mut ui = Ui::new();
    let company = ui.put(paths::company(), company.to_string());
    let error = ui.put(paths::notice(), String::new());
    let card = LoginCard::new(act::login_again())
        .company(company)
        .error(error);
    let card = ui.add("card", card);
    let dialog = Dialog::new("다시 로그인하십시오", Vec::new(), act::close_dialog())
        .size(DialogSize::Small)
        .note("로그인이 끝났습니다. 쓰던 내용은 그대로 있습니다.")
        .child(card);
    ui.surface(SurfaceId::Dialog, dialog)
}

pub fn close_dialog() -> Vec<Message> {
    vec![Message::delete(SurfaceId::Dialog)]
}

pub fn failed(text: &str, is_again: bool) -> Vec<Message> {
    let surface = if is_again {
        SurfaceId::Dialog
    } else {
        SurfaceId::Main
    };
    let at: At<String> = paths::notice();
    vec![Message::set(surface, &at, &text.to_string())]
}

/// What a user sees after the right password: the whole application, or the screen that was there. The frame may show
/// another user by now, but it must not be made again: the browser would leave the screen.
pub fn enter(ask: &Ask, tx: &mut Tx, reply: &mut Reply, is_again: bool) -> Res<()> {
    if !is_again {
        return super::start(ask, tx, reply);
    }
    reply.close_dialog();
    let name = user_name(tx)?;
    reply.set_shell(&paths::user(), &name);
    let account = own_account(ask, tx)?;
    reply.set_shell(&paths::account(), &account);
    let url = elsewhere(ask, tx)?;
    reply.set_shell(&paths::elsewhere(), &url);
    super::renew(ask, tx, reply)?;
    reply.notice(Tone::Good, "다시 로그인했습니다.");
    Ok(())
}
