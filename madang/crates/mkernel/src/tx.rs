//! A transaction: everything that code can do with records.

mod access;
mod actions;
mod activities;
mod automate;
mod change;
mod check;
mod compile;
mod compute;
mod connection;
mod copy;
mod create;
mod delete;
mod draft;
mod drafts;
mod extras;
mod finish;
mod groups;
mod history;
mod inbox;
mod lines;
mod messages;
mod names;
mod news;
pub(crate) mod notices;
mod number;
mod order;
mod outbox;
mod plan;
mod read;
mod record;
pub(crate) mod replies;
mod review;
mod route;
mod save;
mod savepoint;
mod scan;
mod script;
mod search;
mod seed;
mod service;
mod setting;
mod split;
mod track;
mod write;

use crate::def::registry::{FieldNo, ModelNo, Registry};
use crate::def::script::Batch;
use crate::store::{Store, Undo};
use crate::vals::Vals;
use crate::value::Value;
use mbase::{Date, DateTime, Error, Res, Zone};
use std::collections::{BTreeMap, BTreeSet};

pub use activities::{Activity, Close, Closed, Task};
pub use connection::claimed_connection;
pub use draft::{Draft, DraftLine};
pub(crate) use drafts::{DRAFTS, may_leave};
pub use drafts::{DraftState, DraftText, Goods, Order, Told as ToldLetter, Written};
pub(crate) use extras::{EXTRA, EXTRA_OPTION, EXTRA_VALUE};
pub use extras::{Extra, ExtraKind, ExtraTest};
pub use groups::Group;
pub use history::{LogChange, LogEntry};
pub use inbox::Received;
pub use messages::{Letter, Message, Way};
pub use news::{News, Told};
pub use outbox::{End, Kind as ParcelKind, Parcel, Sending, Settle, State};
pub use record::{Record, Sent};
pub(crate) use replies::take_reply;
pub use replies::{Decide, Doubt, Held};
pub use review::Note;
pub use savepoint::Savepoint;
pub use search::Query;

/// How deep writes, hooks and functions may call each other.
const MAX_NESTING: usize = 32;

/// Where somebody has logged in. Each side has only its own part of the groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// The daily work: every group but the one of the administrators.
    Office,
    /// The administration: the groups of the administrators and of all users, and no other.
    Admin,
    /// The people of our customers. No group counts there, so no rule opens anything, and what a module answers them it has
    /// to read for them itself.
    Customer,
}

/// Who asks, from where, and in which company they work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ctx {
    uid: i64,
    sudo: bool,
    /// `None` is the program itself, whose groups all count.
    channel: Option<Channel>,
    company: Option<i64>,
}

impl Ctx {
    /// The system itself: no access checks.
    pub fn system() -> Ctx {
        Ctx {
            uid: crate::system::SYSTEM_USER,
            sudo: true,
            channel: None,
            company: None,
        }
    }

    /// A user at the daily work. Even an administrator has no rights as such here.
    pub fn user(uid: i64) -> Ctx {
        Ctx::at(Channel::Office, uid)
    }

    /// An administrator in the administration. Nobody else gets a transaction with it.
    pub fn admin(uid: i64) -> Ctx {
        Ctx::at(Channel::Admin, uid)
    }

    pub fn at(channel: Channel, uid: i64) -> Ctx {
        Ctx {
            uid,
            sudo: false,
            channel: Some(channel),
            company: None,
        }
    }

    /// Another of the user's companies than the default one.
    pub fn company(mut self, company: i64) -> Ctx {
        self.company = Some(company);
        self
    }
}

/// Get one from `Db::run`. A change is seen by the next read, and nothing is kept unless `run` succeeds.
pub struct Tx<'a> {
    pub(crate) reg: &'a Registry,
    pub(crate) store: &'a mut Store,
    pub(crate) undo: Vec<Undo>,
    work: Work,
    uid: i64,
    sudo: bool,
    channel: Option<Channel>,
    company: Option<i64>,
    companies: Vec<i64>,
    now: DateTime,
    /// Whether a module takes in what a connection has brought.
    receiving: bool,
    /// Those of the action that runs now.
    args: Vals,
    frames: Vec<compute::Frame>,
    shields: Vec<compute::Shield>,
    /// Computed values that aren't stored. Any change empties it.
    cache: BTreeMap<(FieldNo, i64), Value>,
    access: access::Known,
    /// Any change empties it too.
    last_found: Option<search::Found>,
    /// How many writes are in each other now, and how many were when the running hook started.
    depth: usize,
    floor: usize,
    mode: Mode,
    /// Why a write stopped halfway. Only taking it back lets the transaction go on.
    failed: Option<Error>,
    /// Whether mistakes that users can live with are refused, or only logged.
    strict: bool,
    spent: script::Spent,
    /// How many records a search may look at.
    most_rows: Option<usize>,
    /// A rule that somebody has written is at work, see `automate`. No script of a module follows from it.
    is_automatic: bool,
}

/// What is still to be done before a commit.
#[derive(Debug, Clone, Default)]
struct Work {
    todo: BTreeMap<FieldNo, BTreeSet<i64>>,
    /// Marked values that a user may have set, with the numbers of the causes that they were marked for. If none of
    /// those changes, they stay.
    doubts: BTreeMap<(FieldNo, i64), BTreeSet<usize>>,
    causes: BTreeMap<usize, compute::Cause>,
    last_cause: usize,
    checks: BTreeMap<usize, BTreeSet<i64>>,
    hooks: BTreeMap<usize, BTreeSet<i64>>,
    /// The values of tracked fields before this transaction.
    before: BTreeMap<(ModelNo, i64), BTreeMap<FieldNo, Value>>,
    created: BTreeSet<(ModelNo, i64)>,
    /// Values of new records that somebody waits for a change of, and that were never set or computed yet.
    unborn: BTreeSet<(FieldNo, i64)>,
    notices: Vec<String>,
    /// Only in a draft: the lines of each x2many that was changed.
    drafted: BTreeMap<(FieldNo, i64), lines::Drafted>,
    /// Only in a draft: what the user and the handlers wrote.
    written: BTreeSet<(FieldNo, i64)>,
    /// Only in a draft: what new records got by default.
    defaulted: BTreeSet<(FieldNo, i64)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Normal,
    /// Checks only read.
    Checking,
    /// Nothing will be kept: no hooks, no history, no checks.
    Draft,
}

impl<'a> Tx<'a> {
    pub(crate) fn begin(
        reg: &'a Registry,
        store: &'a mut Store,
        ctx: &Ctx,
        now: DateTime,
        strict: bool,
    ) -> Res<Tx<'a>> {
        let mut tx = Tx {
            reg,
            store,
            undo: Vec::new(),
            work: Work::default(),
            uid: ctx.uid,
            sudo: true,
            channel: ctx.channel,
            company: None,
            companies: Vec::new(),
            now,
            receiving: false,
            args: Vals::new(),
            frames: Vec::new(),
            shields: Vec::new(),
            cache: BTreeMap::new(),
            access: access::Known::default(),
            last_found: None,
            depth: 0,
            floor: 0,
            mode: Mode::Normal,
            failed: None,
            strict,
            spent: script::Spent::default(),
            most_rows: None,
            is_automatic: false,
        };
        tx.enter(ctx)?;
        tx.sudo = ctx.sudo;
        Ok(tx)
    }

    fn enter(&mut self, ctx: &Ctx) -> Res<()> {
        if !self.exists("res.users", ctx.uid)? {
            // The system user is only missing while the very first records are made.
            return if ctx.sudo {
                Ok(())
            } else {
                Err(Error::Access("사용자를 찾을 수 없습니다.".to_string()))
            };
        }
        if !ctx.sudo && !self.flag("res.users", ctx.uid, "active")? {
            return Err(Error::Access("사용할 수 없는 계정입니다.".to_string()));
        }
        // Nobody of a customer comes in where we work, whatever groups they have been given, and none of us where they do.
        if let Some(channel) = ctx.channel
            && (channel == Channel::Customer) != self.flag("res.users", ctx.uid, "is_outsider")?
        {
            return Err(Error::Access("여기서 쓸 수 없는 계정입니다.".to_string()));
        }
        if ctx.channel == Some(Channel::Admin) && !self.is_admin(ctx.uid)? {
            return Err(Error::Access("시스템 관리자만 할 수 있습니다.".to_string()));
        }
        self.company = self.link("res.users", ctx.uid, "company_id")?;
        self.companies = self.links("res.users", ctx.uid, "company_ids")?;
        if let Some(company) = ctx.company {
            let known = ctx.sudo && self.exists("res.company", company)?;
            if !known && !self.companies.contains(&company) {
                return Err(Error::Access(
                    "이 회사에서 일할 권한이 없습니다.".to_string(),
                ));
            }
            self.company = Some(company);
        }
        if let Some(company) = self.company
            && !self.companies.contains(&company)
        {
            self.companies.push(company);
        }
        Ok(())
    }

    pub fn registry(&self) -> &'a Registry {
        self.reg
    }

    pub fn uid(&self) -> i64 {
        self.uid
    }

    /// Whether nobody has asked for this but the program itself. `sudo` doesn't make it so: the user stays the same.
    pub fn is_program(&self) -> bool {
        self.uid == crate::system::SYSTEM_USER
    }

    /// The company that the user works in now.
    pub fn company(&self) -> Option<i64> {
        self.company
    }

    /// All companies that the user may see.
    pub fn companies(&self) -> &[i64] {
        self.companies.as_slice()
    }

    /// The number that this transaction gets if it changes something.
    fn seq(&self) -> i64 {
        self.store.commits.saturating_add(1)
    }

    /// The same moment during the whole transaction.
    pub fn now(&self) -> DateTime {
        self.now
    }

    /// The date where the company is.
    pub fn today(&self) -> Date {
        self.now.date_in(self.zone())
    }

    /// The zone of the company. Without one it is Korea's.
    pub fn zone(&self) -> Zone {
        let zone = || {
            let def = self.reg.field("res.company", "zone").ok()?;
            let table = self.store.table(def.model).ok()?;
            Zone::parse(table.value(self.company?, def.slot?)?.text()).ok()
        };
        zone().unwrap_or(Zone::KST)
    }

    /// Whether this transaction has made the record. To the handler of a form it says that nobody has saved it yet.
    pub fn is_new(&self, model: &str, id: i64) -> Res<bool> {
        let model = self.reg.model(model)?.no;
        Ok(self.work.created.contains(&(model, id)))
    }

    /// Runs `work` without access checks, still in the name of the user.
    pub fn sudo<T, F: FnOnce(&mut Tx<'a>) -> Res<T>>(&mut self, work: F) -> Res<T> {
        let before = std::mem::replace(&mut self.sudo, true);
        let result = work(self);
        self.sudo = before;
        result
    }

    /// Runs `work` with the rights that another user has at the daily work now, for what they have asked for earlier.
    fn as_user<T, F: FnOnce(&mut Tx<'a>) -> Res<T>>(
        &mut self,
        user: i64,
        company: Option<i64>,
        work: F,
    ) -> Res<T> {
        let mut ctx = Ctx::user(user);
        ctx.company = company;
        let before = (self.uid, self.sudo, self.channel, self.company);
        let companies = self.companies.clone();
        self.forget();
        (self.uid, self.channel, self.sudo) = (user, ctx.channel, true);
        let result = self.enter(&ctx).and_then(|()| {
            self.sudo = false;
            work(self)
        });
        (self.uid, self.sudo, self.channel, self.company) = before;
        self.companies = companies;
        self.forget();
        result
    }

    /// Runs `work` in another company, for a document that belongs to it.
    pub fn in_company<T, F: FnOnce(&mut Tx<'a>) -> Res<T>>(
        &mut self,
        company: Option<i64>,
        work: F,
    ) -> Res<T> {
        let before = self.company;
        self.company = company.or(before);
        self.forget();
        let result = work(self);
        self.company = before;
        self.forget();
        result
    }

    /// Tells the user something that doesn't stop the work, such as a warning in a draft.
    pub fn notice(&mut self, text: &str) {
        self.work.notices.push(text.to_string());
    }

    pub fn notices(&self) -> &[String] {
        self.work.notices.as_slice()
    }

    /// Runs several writes as one, like an action does: hooks see their result and never what is half done. For
    /// functions of a module that others may call from anywhere, such as from a hook.
    pub fn together<T, F: FnOnce(&mut Tx<'a>) -> Res<T>>(&mut self, work: F) -> Res<T> {
        self.op(work)
    }

    /// One write of a module with all that follows from it. Hooks run when the outermost one is complete.
    fn op<T, F: FnOnce(&mut Tx<'a>) -> Res<T>>(&mut self, work: F) -> Res<T> {
        if let Some(error) = &self.failed {
            return Err(error.clone());
        }
        if !self.frames.is_empty() || self.mode == Mode::Checking {
            return Err(Error::Bug(
                "computations and checks must not write records".to_string(),
            ));
        }
        if self.depth >= MAX_NESTING {
            return Err(Error::Bug(
                "writes and hooks call each other without end".to_string(),
            ));
        }
        let changes = self.undo.len();
        self.depth = self.depth.saturating_add(1);
        let mut result = work(self);
        if result.is_ok() && self.depth == self.floor.saturating_add(1) {
            let floor = std::mem::replace(&mut self.floor, self.depth);
            if let Err(error) = self.run_hooks() {
                result = Err(error);
            }
            self.floor = floor;
        }
        self.depth = self.depth.saturating_sub(1);
        if let Err(error) = &result
            && self.undo.len() != changes
        {
            self.failed = Some(error.clone());
        }
        result
    }

    /// Hooks also run where there is no action, so they never see the arguments of one.
    fn run_hooks(&mut self) -> Res<()> {
        let args = std::mem::take(&mut self.args);
        let result = self.run_waiting_hooks();
        self.args = args;
        result
    }

    fn run_waiting_hooks(&mut self) -> Res<()> {
        while let Some((hook, ids)) = self.work.hooks.pop_first() {
            let Some(hook) = self.reg.hooks.get(hook) else {
                continue;
            };
            if self.is_automatic && matches!(hook.run, Batch::Script(_)) {
                continue;
            }
            let ids = self.existing(hook.model, ids)?;
            if !ids.is_empty() {
                self.sudo(|tx| tx.call_batch(hook.run, &ids))?;
            }
        }
        Ok(())
    }

    /// Leaves out records that were deleted meanwhile.
    fn existing(&self, model: ModelNo, ids: BTreeSet<i64>) -> Res<Vec<i64>> {
        let rows = &self.store.table(model)?.rows;
        Ok(ids.into_iter().filter(|id| rows.has(*id)).collect())
    }

    /// After a change, nothing that was derived from the old state holds.
    fn forget(&mut self) {
        self.cache.clear();
        self.last_found = None;
        self.access.records.clear();
        self.access.plans.clear();
    }
}
