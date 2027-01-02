use crate::def::registry::{FieldNo, Registry};
use crate::disk::{Fault, Files, Kept, Postgres, Twin, Which};
use crate::store::{Store, no_slot};
use crate::system;
use crate::tx::Note;
use crate::tx::{Ctx, Tx};
use crate::value::Value;
use mbase::{Clock, Error, Res, platform};
use mpg::Place;
use mpg::testing::{Base, is_asked};
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

/// All data of an installation. One transaction runs at a time.
pub struct Db {
    reg: Arc<Registry>,
    store: Store,
    clock: Clock,
    files: Option<Files>,
    /// Never together with `files`.
    postgres: Option<Postgres>,
    /// The data folder, if the records are in PostgreSQL.
    _lock: Option<File>,
    /// Set while a transaction runs. If it is still set when the next one starts, the last one was cut off or couldn't be
    /// taken back, and the records in memory can't be trusted.
    running: bool,
    news: Vec<Note>,
}

impl Db {
    /// Opens the files in `dir`, or makes them. Refuses damaged files and a folder that is in use.
    pub fn open(dir: &Path, registry: Registry, clock: Clock) -> Res<Db> {
        let (files, loaded) = Files::open(dir, &registry)?;
        let known = loaded.store.commits;
        let mut db = Db {
            reg: Arc::new(registry),
            store: loaded.store,
            clock,
            files: None,
            postgres: None,
            _lock: None,
            running: false,
            news: Vec::new(),
        };
        db.bring_up(&loaded.added)?;
        // Until here nothing was written, so a program that can't start leaves the files as they were.
        let is_new = loaded.outdated || db.store.commits != known;
        db.files = Some(files);
        if is_new {
            db.checkpoint()?;
        }
        Ok(db)
    }

    /// Keeps the records in PostgreSQL instead of files. An empty database gets its tables. Refuses one that another
    /// program is using. If this fails, nothing in the database has changed.
    /// `Home` makes sure that it is the right one.
    pub fn open_in_postgres(place: Place, registry: Registry, clock: Clock) -> Res<Db> {
        Db::open_with(place, &Which::Any, None, registry, clock)
    }

    pub(crate) fn open_with(
        place: Place,
        which: &Which,
        lock: Option<File>,
        registry: Registry,
        clock: Clock,
    ) -> Res<Db> {
        let (postgres, store, added) = Postgres::open(place, which, &registry)?;
        let mut db = Db {
            reg: Arc::new(registry),
            store,
            clock,
            files: None,
            postgres: Some(postgres),
            _lock: lock,
            running: false,
            news: Vec::new(),
        };
        db.bring_up(&added)?;
        if let Some(postgres) = &mut db.postgres {
            postgres.started()?;
        }
        Ok(db)
    }

    /// Empty, for a test: in memory, or in a PostgreSQL if the tests are run for that.
    pub fn for_tests(registry: Registry, clock: Clock) -> Res<Db> {
        if is_asked() {
            return Db::open_in_postgres(Base::new()?.place, registry, clock);
        }
        Db::in_memory(registry, clock)
    }

    /// Without files, for tests. It is stricter: a computation that reads what it didn't declare is an error here,
    /// and only a warning in the log otherwise.
    pub fn in_memory(registry: Registry, clock: Clock) -> Res<Db> {
        let mut db = Db {
            store: Store::new(&registry)?,
            reg: Arc::new(registry),
            clock,
            files: None,
            postgres: None,
            _lock: None,
            running: false,
            news: Vec::new(),
        };
        db.bring_up(&[])?;
        Ok(db)
    }

    /// Brings the records in line with the program.
    fn bring_up(&mut self, added: &[FieldNo]) -> Res<()> {
        let mut news = Vec::new();
        self.run(&Ctx::system(), |tx| {
            let review = tx.changed_sources()?;
            let later = tx.fill_added(added)?;
            system::sync(tx, &mut news)?;
            tx.note_sources()?;
            tx.review(&review, later, &mut news)
        })?;
        self.news = news;
        Ok(())
    }

    /// What the administrator should know of this start: what a new version of a module has changed in the records and in
    /// the rights, and what is left to do by hand.
    pub fn news(&self) -> &[Note] {
        self.news.as_slice()
    }

    /// All records as they are now, to be tried with other models in `dir`. This one goes on.
    pub fn twin(&self, dir: &Path) -> Res<Twin> {
        self.check_whole()?;
        Twin::new(dir, &self.reg, &self.store)
    }

    pub fn registry(&self) -> &Arc<Registry> {
        &self.reg
    }

    pub fn clock(&self) -> &Clock {
        &self.clock
    }

    /// Runs a transaction. If `work` succeeds and every check holds, all of it is on the disk when this returns.
    /// Otherwise nothing has happened.
    pub fn run<T, F: FnOnce(&mut Tx) -> Res<T>>(&mut self, ctx: &Ctx, work: F) -> Res<T> {
        self.check_whole()?;
        self.confirm()?;
        let result = self.run_in(ctx, work);
        if !self.running
            && let Some(files) = &mut self.files
            && let Err(error) = files.tend(&self.reg, &self.store)
        {
            platform::log("error", &format!("no snapshot: {error}"));
        }
        result
    }

    /// Makes sure that the records in memory are still those in PostgreSQL.
    fn confirm(&mut self) -> Res<()> {
        let Some(postgres) = &mut self.postgres else {
            return Ok(());
        };
        postgres.confirm().unwrap_or_else(|error| {
            self.running = true;
            Err(error)
        })
    }

    /// Reads everything in PostgreSQL again and compares it with the memory. Without PostgreSQL there is nothing to do.
    pub fn compare(&mut self) -> Res<()> {
        self.check_whole()?;
        self.confirm()?;
        match &mut self.postgres {
            Some(postgres) => postgres.compare(&self.reg, &self.store),
            None => Ok(()),
        }
    }

    /// Whether nothing works any more until the records are opened again: PostgreSQL has other ones than the memory, or a
    /// transaction was cut off.
    pub fn is_lost(&self) -> bool {
        self.running
    }

    fn is_strict(&self) -> bool {
        self.files.is_none() && self.postgres.is_none()
    }

    /// What a transaction left half done must not be read, and even less be written to the disk.
    fn check_whole(&self) -> Res<()> {
        if self.running {
            return Err(Error::Bug(
                "an earlier transaction was cut off, the program has to be restarted".to_string(),
            ));
        }
        Ok(())
    }

    fn run_in<T, F: FnOnce(&mut Tx) -> Res<T>>(&mut self, ctx: &Ctx, work: F) -> Res<T> {
        let strict = self.is_strict();
        let mut tx = Tx::begin(&self.reg, &mut self.store, ctx, self.clock.now(), strict)?;
        self.running = true;
        let mut is_unknown = false;
        let result = work(&mut tx).and_then(|value| {
            tx.finish()?;
            Ok(value)
        });
        let result = result.and_then(|value| {
            let commit = tx.commit()?;
            if let (Some(files), Some(commit)) = (&mut self.files, &commit) {
                files.append(commit)?;
            }
            if let (Some(postgres), Some(commit)) = (&mut self.postgres, &commit) {
                match postgres.append(commit) {
                    Kept::Yes => {}
                    Kept::No(error) => return Err(error),
                    Kept::Unknown(error) => {
                        is_unknown = true;
                        return Err(error);
                    }
                }
            }
            Ok((value, commit.is_some()))
        });
        match result {
            Ok((value, has_changed)) => {
                if has_changed {
                    self.store.commits = self.store.commits.saturating_add(1);
                }
                self.running = false;
                Ok(value)
            }
            Err(error) => {
                tx.rollback()?;
                // What isn't known to be in PostgreSQL can't be taken back here for sure, so nobody may go on.
                self.running = is_unknown;
                Err(error)
            }
        }
    }

    /// Writes a new snapshot, and gives back when it is complete. By itself this happens when the log has grown, and
    /// then nobody waits for it.
    pub fn checkpoint(&mut self) -> Res<()> {
        self.checkpoint_during(|_| {})
    }

    /// For tests: `work` runs after the snapshot was begun and before anything of it is on the disk. The snapshot has
    /// nothing of what it does.
    pub fn checkpoint_during<F: FnOnce(&mut Db)>(&mut self, work: F) -> Res<()> {
        self.check_whole()?;
        let Some(files) = &mut self.files else {
            work(self);
            return Ok(());
        };
        if let Err(error) = files.wait() {
            platform::log("error", &format!("no snapshot: {error}"));
        }
        let checkpoint = files.begin(&self.reg, &self.store)?;
        work(self);
        checkpoint.run();
        self.files.as_mut().map_or(Ok(()), |files| files.wait())
    }

    /// For tests: makes one of the next changes to the files fail.
    pub fn simulate(&mut self, fault: Fault) {
        if let Some(files) = &mut self.files {
            files.simulate(fault);
        }
    }

    /// For tests: changes a record in memory as somebody would who gets at the files, past every rule and check. No module
    /// ever gets a `Db`.
    pub fn forge<V: Into<Value>>(&mut self, model: &str, id: i64, name: &str, value: V) -> Res<()> {
        let field = self.reg.field(model, name)?;
        let slot = field.slot.ok_or_else(|| no_slot(name))?;
        let table = self.store.table_mut(field.model)?;
        table.set(id, slot, &value.into())?;
        Ok(())
    }

    /// For tests: takes a record away in the same way.
    pub fn forge_gone(&mut self, model: &str, id: i64) -> Res<()> {
        let model = self.reg.model(model)?.no;
        self.store.table_mut(model)?.remove(id)?;
        Ok(())
    }

    /// Looks for anything that shouldn't be: indexes that differ from the records, links that lead nowhere, stored
    /// computed values that a new computation gives otherwise (apart from editable ones), and broken constraints.
    pub fn audit(&mut self) -> Res<()> {
        self.check_whole()?;
        self.confirm()?;
        let strict = self.is_strict();
        let now = self.clock.now();
        let mut tx = Tx::begin(&self.reg, &mut self.store, &Ctx::system(), now, strict)?;
        let result = tx.audit();
        tx.rollback()?;
        result
    }
}
