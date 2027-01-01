//! Which file handles what. Owners: `list` and `report` belong to the list side, `form` and `dialog` to the form side,
//! `shell` to the shell side.

use crate::a2ui::Tone;
use crate::act::{Target, What};
use crate::ask::Ask;
use crate::place::Place;
use crate::reply::Reply;
use crate::{dialog, drafts, form, list, news, report, screen, shell, todo};
use mbase::{Error, Res};
use mkernel::Tx;

/// Whoever handles something on a screen can rely on it that the user may see this screen: the list, the report, or the
/// model and the record of the form.
pub fn act(ask: &Ask, tx: &mut Tx, reply: &mut Reply, what: &What) -> Res<()> {
    // A form whose record somebody else has deleted must have a way out.
    if !matches!(what, What::Discard) {
        screen::must_visit(ask, tx, &ask.here)?;
    }
    match (what, &ask.here) {
        (What::Start, _) => shell::start(ask, tx, reply)?,
        (What::Go(place), _) => {
            // A dialog is about what was behind it.
            reply.close_dialog();
            screen::show(ask, tx, reply, place)?;
        }
        (What::Lost, _) => return Err(Error::NotFound(shell::errors::GONE.to_string())),

        (What::Query, Place::List(_)) => list::query(ask, tx, reply)?,
        (What::Pick { category, series }, Place::List(_)) => {
            list::pick(ask, tx, reply, category, series)?;
        }
        (What::View(mode), Place::List(_)) => list::view(ask, tx, reply, *mode)?,
        (What::Row { id, .. }, Place::List(_)) => list::open_row(ask, tx, reply, id)?,
        (What::Move(moved), Place::List(_)) => list::board::move_card(ask, tx, reply, moved)?,
        (What::MoveDays(moved), Place::List(_)) => list::days::move_days(ask, tx, reply, moved)?,

        (What::Query, Place::Report(_)) => report::query(ask, tx, reply)?,
        (What::Answer(answers), Place::Report(_)) => report::answer(ask, tx, reply, answers)?,
        (What::Row { id, cell }, Place::Report(_)) => {
            report::open_row(ask, tx, reply, id, cell)?;
        }

        (What::New, _) => form::new(ask, tx, reply)?,
        (What::Edit, Place::Form(place)) => form::edit(ask, tx, reply, place)?,
        (What::Change(change), Place::Form(place)) => {
            form::change(ask, tx, reply, place, change)?;
        }
        (What::Save, Place::Form(place)) => form::save(ask, tx, reply, place)?,
        (What::Discard, Place::Form(place)) => form::discard(ask, tx, reply, place)?,
        (What::Related(name), Place::Form(place)) => {
            form::related::open(ask, tx, reply, place, name)?;
        }
        (What::Post(text), Place::Form(place)) => form::log::post(ask, tx, reply, place, text)?,
        (What::Decide { entry, how }, Place::Form(place)) => {
            form::log::decide(tx, reply, place, entry, *how)?;
        }
        (What::Settle { entry, how }, Place::Form(place)) => {
            form::log::settle(tx, reply, place, entry, *how)?;
        }

        (What::NewTodo, Place::Form(place)) => todo::open(ask, tx, reply, place)?,
        (What::CloseTodo { id, how }, Place::Form(_) | Place::Home) => {
            todo::close(ask, tx, reply, *id, *how)?;
        }

        (What::Follow(on), Place::Form(place)) => news::follow(ask, tx, reply, place, *on)?,
        (What::SeeNews(id), Place::Home) => news::see(ask, tx, reply, *id)?,

        (What::AskDraft(words), Place::Form(place)) => {
            drafts::ask(ask, tx, reply, place, words)?;
        }
        (What::DropDraft(id), Place::Form(place)) => {
            drafts::drop(ask, tx, reply, place, *id)?;
        }

        (What::Run(run), here) => match (&run.on, here) {
            (Target::Record, Place::Form(place)) => {
                form::run(ask, tx, reply, place, &run.action, &run.value)?;
            }
            (Target::Rows(ids), Place::List(_)) => list::run(ask, tx, reply, &run.action, ids)?,
            (Target::Queue { queue, id }, _) => {
                shell::home::queue::run(ask, tx, reply, queue, *id, run)?;
            }
            _ => return Err(misplaced()),
        },
        (What::Submit { dialog, action }, _) => dialog::submit(ask, tx, reply, dialog, action)?,
        (What::CloseDialog, _) => reply.close_dialog(),

        // `App` has taken care of these.
        (What::Login(_) | What::Logout, _) => {}
        _ => return Err(misplaced()),
    }
    for text in tx.notices().to_vec() {
        reply.notice(Tone::Info, &text);
    }
    // What others do changes the figures on the rail too, so they come with every new screen.
    if what.writes() || matches!(what, What::Go(_)) {
        shell::renew(ask, tx, reply)?;
    }
    Ok(())
}

fn misplaced() -> Error {
    Error::Invalid("이 화면에서는 할 수 없습니다.".to_string())
}
