//! Where the records of an installation are: in the files of its data folder, or in PostgreSQL.
//!
//! In the second case the folder has the file `postgres` with a number that the database has too. So nobody can take up
//! old files, an empty database or that of another installation by leaving out or mistyping an option.

use super::checkpoint::Twin;
use super::postgres::{Postgres, Which};
use super::raw::Raw;
use super::{Files, LOG, NEXT_LOG, SNAPSHOT, open_private, snapshot};
use crate::db::Db;
use crate::def::registry::Registry;
use mbase::crypto::{random_bytes, to_hex};
use mbase::{Clock, Error, Res};
use mpg::Place;
use mpg::testing::{Base, is_asked};
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

const MARK: &str = "postgres";
const DRAFT: &str = "moving";

#[derive(Clone)]
pub struct Home {
    folder: PathBuf,
    postgres: Option<Place>,
}

/// What the file `postgres` says.
enum Mark {
    None,
    /// The database is being filled for the first time. What counts are the files, if there are any.
    Begun(String),
    /// What counts is the database.
    Valid(String),
}

impl Home {
    pub fn new(folder: &Path, postgres: Option<Place>) -> Home {
        Home {
            folder: folder.to_path_buf(),
            postgres,
        }
    }

    /// For a test: files, or an empty PostgreSQL if the tests are run for that. Another test gets that one as soon as the
    /// second value is dropped.
    pub fn for_tests(folder: &Path) -> Res<(Home, Option<Base>)> {
        let base = if is_asked() { Some(Base::new()?) } else { None };
        let place = base.as_ref().map(|base| base.place.clone());
        Ok((Home::new(folder, place), base))
    }

    pub fn folder(&self) -> &Path {
        self.folder.as_path()
    }

    pub fn is_in_postgres(&self) -> bool {
        self.postgres.is_some()
    }

    /// Opens the records, or makes an empty installation.
    pub fn open(&self, registry: Registry, clock: Clock) -> Res<Db> {
        let Some(place) = &self.postgres else {
            if let Mark::Valid(_) = self.mark()? {
                return Err(self.refuse("자료가 PostgreSQL에 있습니다. --database를 적으십시오."));
            }
            return Db::open(self.folder(), registry, clock);
        };
        let lock = super::lock(self.folder())?;
        let which = match self.mark()? {
            Mark::Valid(id) => Which::Known(id),
            _ if self.has_files() => {
                return Err(self.refuse(
                    "자료가 파일에 있습니다. --move-to-postgres로 먼저 옮기거나 --database를 빼십시오.",
                ));
            }
            Mark::Begun(id) => Which::New(id),
            Mark::None => {
                let id = to_hex(&random_bytes(16)?);
                self.put_mark("begun", &id)?;
                Which::New(id)
            }
        };
        let db = Db::open_with(place.clone(), &which, Some(lock), registry, clock)?;
        if let Which::New(id) = &which {
            self.put_mark("valid", id)?;
        }
        Ok(db)
    }

    /// Makes the records in PostgreSQL what a snapshot has. Nobody may have them open.
    pub fn put_back(&self, copy: &Path) -> Res<()> {
        let (Some(place), Mark::Valid(id)) = (&self.postgres, self.mark()?) else {
            return Err(self.refuse("자료가 PostgreSQL에 있지 않습니다."));
        };
        let (raw, _) = snapshot::read(copy)?;
        Postgres::fill(place.clone(), &Which::Known(id), &raw)
    }

    /// Copies all records from the files to an empty database, and compares them there. The files go into `to`, a new
    /// folder. Whenever it is cut off, either the files count or the database does, and it can be called again.
    pub fn move_to_postgres(&self, to: &Path) -> Res<usize> {
        let place = self.place()?;
        let _lock = super::lock(self.folder())?;
        let id = match self.mark()? {
            Mark::Valid(_) => return Err(self.refuse("자료가 이미 PostgreSQL에 있습니다.")),
            _ if !self.has_files() => return Err(self.refuse("옮길 자료가 없습니다.")),
            Mark::Begun(id) => id,
            Mark::None => to_hex(&random_bytes(16)?),
        };
        let raw = Files::read(self.folder())?;
        self.put_mark("begun", &id)?;
        Postgres::fill(place, &Which::New(id.clone()), &raw)?;
        self.put_mark("valid", &id)?;
        fs::create_dir_all(to)?;
        for name in [SNAPSHOT, LOG, NEXT_LOG] {
            let from = self.folder().join(name);
            if from.as_path().exists() {
                fs::rename(from, to.join(name))?;
            }
        }
        File::open(to)?.sync_all()?;
        self.sync()?;
        Ok(raw.count())
    }

    /// The other way round. The database stays as it is, but this folder doesn't know it any more.
    pub fn move_to_files(&self) -> Res<usize> {
        let place = self.place()?;
        let _lock = super::lock(self.folder())?;
        let Mark::Valid(id) = self.mark()? else {
            return Err(self.refuse("자료가 PostgreSQL에 있지 않습니다."));
        };
        // Nobody else can open the database before this is dropped.
        let (_postgres, raw) = Postgres::read(place, &Which::Known(id))?;
        let draft = self.folder().join(DRAFT);
        let draft = draft.as_path();
        if draft.exists() {
            fs::remove_dir_all(draft)?;
        }
        Twin::of(draft, &raw).write()?;
        let (written, _) = snapshot::read(draft.join(SNAPSHOT).as_path())?;
        if let Some(what) = raw.difference(&written) {
            return Err(self.refuse(&format!("옮긴 자료가 처음과 다릅니다: {what}")));
        }
        // What may be left of earlier files would count again.
        for name in [NEXT_LOG, LOG] {
            remove(self.folder().join(name).as_path())?;
        }
        fs::rename(draft.join(SNAPSHOT), self.folder().join(SNAPSHOT))?;
        fs::remove_dir_all(draft)?;
        self.sync()?;
        remove(self.folder().join(MARK).as_path())?;
        self.sync()?;
        Ok(raw.count())
    }

    fn place(&self) -> Res<Place> {
        let place = self.postgres.clone();
        place.ok_or_else(|| self.refuse("--database를 함께 적으십시오."))
    }

    fn has_files(&self) -> bool {
        let is_there = |name: &str| self.folder().join(name).as_path().exists();
        is_there(SNAPSHOT) || is_there(LOG)
    }

    fn mark(&self) -> Res<Mark> {
        let text = match fs::read_to_string(self.folder().join(MARK)) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Mark::None),
            Err(error) => return Err(Error::from(error)),
        };
        match text.trim_end().split_once(' ') {
            Some(("begun", id)) => Ok(Mark::Begun(id.to_string())),
            Some(("valid", id)) => Ok(Mark::Valid(id.to_string())),
            _ => Err(self.refuse("postgres 파일을 읽을 수 없습니다.")),
        }
    }

    fn put_mark(&self, state: &str, id: &str) -> Res<()> {
        let new = self.folder().join(format!("{MARK}.new"));
        remove(new.as_path())?;
        let mut file = open_private(new.as_path())?;
        file.write_all(format!("{state} {id}\n").as_bytes())?;
        file.sync_all()?;
        fs::rename(new, self.folder().join(MARK))?;
        self.sync()
    }

    fn sync(&self) -> Res<()> {
        Ok(File::open(self.folder())?.sync_all()?)
    }

    fn refuse(&self, text: &str) -> Error {
        Error::Storage(format!("{}: {text}", self.folder().display()))
    }
}

fn remove(path: &Path) -> Res<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(Error::from(error)),
        _ => Ok(()),
    }
}

/// Used by both ways.
impl Raw {
    pub fn count(&self) -> usize {
        self.tables.iter().map(|table| table.rows.len()).sum()
    }

    /// Where the two have not the same records.
    pub fn difference(&self, other: &Raw) -> Option<String> {
        if self.schema != other.schema || self.tables.len() != other.tables.len() {
            return Some("모델".to_string());
        }
        let tables = self.tables.iter().zip(&other.tables);
        for (model, (here, there)) in self.schema.models.iter().zip(tables) {
            if here.next_id != there.next_id {
                return Some(format!("{}의 다음 번호", model.name));
            }
            if let Some(what) = here.rows.difference(&there.rows) {
                return Some(format!("{} {what}", model.name));
            }
        }
        None
    }
}
