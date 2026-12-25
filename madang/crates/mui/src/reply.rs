use crate::a2ui::{At, Message, Named, RailItem, ShellNotice, Surface, SurfaceId, Tone, Wire};
use crate::paths;
use crate::place::Place;
use mbase::Json;

/// A new screen for `main`.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub place: Place,
    /// The title of the browser tab.
    pub title: String,
    /// The leaf or the stage on the rail to mark: the key of a list or a report, or `today`.
    pub active: String,
    pub surface: Surface,
}

/// Collects what a request changes in the browser. The order of the calls doesn't matter, except among `set`.
#[derive(Debug, Default)]
pub struct Reply {
    page: Option<Page>,
    updates: Vec<Message>,
    dialog: DialogChange,
    dialog_updates: Vec<Message>,
    shell: Option<Surface>,
    shell_updates: Vec<Message>,
    rail: Option<Vec<RailItem>>,
    notice: Option<(Tone, String)>,
    answers: Vec<Message>,
}

#[derive(Debug, Default)]
enum DialogChange {
    #[default]
    Keep,
    Close,
    Open(Surface),
}

impl Reply {
    pub fn new() -> Reply {
        Reply::default()
    }

    /// Replaces the screen, and forgets the updates of the old one. The last page wins.
    pub fn page(&mut self, page: Page) {
        self.updates.clear();
        self.page = Some(page);
    }

    /// Takes over the page of another reply with its updates and its notice.
    pub fn take_page(&mut self, other: Reply) {
        self.page = other.page;
        self.updates = other.updates;
        if let Some((tone, text)) = other.notice {
            self.notice(tone, &text);
        }
    }

    /// Changes data of `main`: of the page in this reply, or else of the one that is there.
    pub fn set<T: Wire>(&mut self, at: &At<T>, value: &T) {
        self.updates.push(Message::set(SurfaceId::Main, at, value));
    }

    pub fn clear<T>(&mut self, at: &At<T>) {
        self.updates.push(Message::clear(SurfaceId::Main, at));
    }

    /// Exchanges components of `main` by their ids. What somebody is typing there stays, which a new page would lose.
    pub fn components(&mut self, components: Vec<Json>) {
        self.updates
            .push(Message::update(SurfaceId::Main, components));
    }

    /// The errors of a form by field, and a line that says what is wrong. Two empty ones take the old errors away.
    pub fn form_errors(&mut self, errors: Named<String>, notice: &str) {
        self.set(&paths::errors(), &errors);
        self.set(&paths::notice(), &notice.to_string());
    }

    pub fn open_dialog(&mut self, surface: Surface) {
        self.dialog = DialogChange::Open(surface);
    }

    pub fn close_dialog(&mut self) {
        self.dialog = DialogChange::Close;
    }

    pub fn set_dialog<T: Wire>(&mut self, at: &At<T>, value: &T) {
        self.dialog_updates
            .push(Message::set(SurfaceId::Dialog, at, value));
    }

    /// The frame of the application, after the start or a login.
    pub fn shell(&mut self, surface: Surface) {
        self.shell = Some(surface);
    }

    pub fn rail(&mut self, rail: Vec<RailItem>) {
        self.rail = Some(rail);
    }

    /// Changes a text of the frame.
    pub fn set_shell(&mut self, at: &At<String>, text: &str) {
        self.shell_updates
            .push(Message::set(SurfaceId::Shell, at, &text.to_string()));
    }

    /// A short message that goes away by itself. A bad one isn't replaced by a better one.
    pub fn notice(&mut self, tone: Tone, text: &str) {
        let is_kept = matches!(&self.notice, Some((kept, _)) if *kept > tone);
        if !is_kept && !text.is_empty() {
            self.notice = Some((tone, text.to_string()));
        }
    }

    pub fn answer<T: Wire>(&mut self, call: &str, value: &T) {
        self.answers.push(Message::answer(call, value));
    }

    pub fn refuse(&mut self, call: &str, code: &str, text: &str) {
        self.answers.push(Message::refuse(call, code, text));
    }

    /// `rid` becomes the id of the notice, so the same answer shows it once.
    pub fn into_messages(self, rid: &str) -> Vec<Message> {
        let mut out = Vec::new();
        if let Some(shell) = self.shell {
            out.push(Message::delete(SurfaceId::Shell));
            out.push(Message::create(shell));
        }
        out.extend(self.shell_updates);
        if let Some(page) = self.page {
            let shell = SurfaceId::Shell;
            out.push(Message::set(
                shell,
                &paths::location(),
                &page.place.location(),
            ));
            out.push(Message::set(shell, &paths::active(), &page.active));
            out.push(Message::set(shell, &paths::tab_title(), &page.title));
            out.push(Message::delete(SurfaceId::Main));
            out.push(Message::create(page.surface));
        }
        if let Some(rail) = self.rail {
            out.push(Message::set(SurfaceId::Shell, &paths::rail(), &rail));
        }
        out.extend(self.updates);
        match self.dialog {
            DialogChange::Keep => {}
            DialogChange::Close => out.push(Message::delete(SurfaceId::Dialog)),
            DialogChange::Open(surface) => {
                out.push(Message::delete(SurfaceId::Dialog));
                out.push(Message::create(surface));
            }
        }
        out.extend(self.dialog_updates);
        if let Some((tone, text)) = self.notice {
            let notice = ShellNotice {
                id: rid.to_string(),
                text,
                tone,
            };
            out.push(Message::set(
                SurfaceId::Shell,
                &paths::shell_notice(),
                &notice,
            ));
        }
        out.extend(self.answers);
        out
    }
}
