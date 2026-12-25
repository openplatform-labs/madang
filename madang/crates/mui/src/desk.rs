//! What the server remembers for a session: little, and only what the browser must not be trusted with. All of it may be
//! forgotten; then the user gets a message and opens the thing again.

use crate::answers::KnownRows;
use crate::place::Place;
use mbase::platform::lock;
use mbase::{Error, Res};
use mkernel::{Domain, Vals};
use std::collections::BTreeMap;
use std::sync::Mutex;

/// The browser sends its requests one after the other, but it may have several tabs.
const MAX_ANSWERS: usize = 16;
const MAX_CONDITIONS: usize = 32;
const MAX_DIALOGS: usize = 16;

/// The condition of `Outcome::OpenList`.
#[derive(Debug, Clone, PartialEq)]
pub struct KeptList {
    pub model: String,
    pub domain: Domain,
    pub title: String,
    /// The screen that it was opened from, which its crumb leads back to.
    pub from: Place,
}

/// A dialog that is open in the browser.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenDialog {
    pub name: String,
    pub model: String,
    pub ids: Vec<i64>,
    /// The arguments of `Outcome::Dialog`. The action gets them together with the answers.
    pub args: Vals,
    /// The rows in its tables. `dialog::open` puts them here.
    pub rows: Vec<KnownRows>,
    /// The screen below it, which is shown again afterwards.
    pub below: Place,
}

#[derive(Debug, Default)]
struct Drawer {
    /// What the session depends on, see `App`.
    seal: String,
    last: u64,
    answers: Vec<(String, String)>,
    lists: Vec<(String, KeptList)>,
    dialogs: Vec<(String, OpenDialog)>,
}

impl Drawer {
    fn number(&mut self) -> String {
        self.last = self.last.wrapping_add(1);
        self.last.to_string()
    }
}

#[derive(Debug, Default)]
pub struct Desks {
    drawers: Mutex<BTreeMap<u64, Drawer>>,
}

/// The part of `Desks` that belongs to one session.
#[derive(Debug, Clone, Copy)]
pub struct Desk<'a> {
    desks: &'a Desks,
    session: u64,
}

impl Desks {
    pub fn of(&self, session: u64) -> Desk<'_> {
        Desk {
            desks: self,
            session,
        }
    }

    /// Forgets the sessions that have ended.
    pub fn sweep<F: Fn(u64) -> bool>(&self, is_live: F) {
        lock(&self.drawers).retain(|session, _| is_live(*session));
    }
}

impl Desk<'_> {
    fn with<T, F: FnOnce(&mut Drawer) -> T>(&self, work: F) -> T {
        work(lock(&self.desks.drawers).entry(self.session).or_default())
    }

    pub fn seal(&self, seal: &str) {
        self.with(|drawer| drawer.seal = seal.to_string());
    }

    pub fn has_seal(&self, seal: &str) -> bool {
        self.with(|drawer| drawer.seal == seal)
    }

    /// What this request was answered before.
    pub fn answer(&self, rid: &str) -> Option<String> {
        self.with(|drawer| find(&drawer.answers, rid))
    }

    pub fn keep_answer(&self, rid: &str, body: &str) {
        self.with(|drawer| {
            push(
                &mut drawer.answers,
                MAX_ANSWERS,
                (rid.to_string(), body.to_string()),
            );
        });
    }

    /// Gives the number for `ListQuery::kept`. The same list keeps its number, so that a row that is opened again and
    /// again pushes nothing out.
    pub fn keep_list(&self, list: KeptList) -> String {
        self.with(|drawer| {
            if let Some(place) = drawer.lists.iter().position(|(_, known)| *known == list) {
                let known = drawer.lists.remove(place);
                let number = known.0.clone();
                drawer.lists.push(known);
                return number;
            }
            let number = drawer.number();
            push(&mut drawer.lists, MAX_CONDITIONS, (number.clone(), list));
            number
        })
    }

    pub fn list(&self, number: &str) -> Res<KeptList> {
        self.with(|drawer| find(&drawer.lists, number))
            .ok_or_else(|| {
                Error::NotFound("오래된 목록 주소입니다. 문서에서 다시 여십시오.".to_string())
            })
    }

    /// Gives the number for `act::submit`.
    pub fn open_dialog(&self, dialog: OpenDialog) -> String {
        self.with(|drawer| {
            let number = drawer.number();
            push(&mut drawer.dialogs, MAX_DIALOGS, (number.clone(), dialog));
            number
        })
    }

    pub fn dialog(&self, number: &str) -> Res<OpenDialog> {
        self.with(|drawer| find(&drawer.dialogs, number))
            .ok_or_else(outdated)
    }

    /// Its action has run, so it must not run again.
    pub fn forget_dialog(&self, number: &str) {
        self.with(|drawer| drawer.dialogs.retain(|(known, _)| known != number));
    }
}

/// The dialog in the browser isn't the one that we know.
pub fn outdated() -> Error {
    Error::Conflict("대화상자가 오래되었습니다. 닫고 다시 여십시오.".to_string())
}

fn find<T: Clone>(items: &[(String, T)], key: &str) -> Option<T> {
    let found = items.iter().find(|(known, _)| known == key);
    found.map(|(_, item)| item.clone())
}

fn push<T>(items: &mut Vec<(String, T)>, limit: usize, item: (String, T)) {
    items.push(item);
    if items.len() > limit {
        items.remove(0);
    }
}
