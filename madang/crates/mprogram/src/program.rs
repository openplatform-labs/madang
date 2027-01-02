//! A program from its modules to its end.

use crate::commerce::Customers;
use crate::config::{self, Bundle, Chore, Config, Data, Door, Wish};
use crate::{connect, first_start, serve, standard};
use app_commerce::evidence::check;
use app_commerce::member;
use app_hr::directory;
use mbase::platform::{log, spawn_named};
use mbase::{Clock, Error, Res, Zone};
use mhttp::{Assets, Request, Server, StopFlag};
use mkernel::{Ctx, Db, Domain, Home, PostgresPlace, Tx};
use mpackage::declare::Base;
use mpackage::manage;
use mpackage::market::make::{self, Made, make};
use mpackage::pack::{Packed, pack};
use mpackage::store::{self, Loaded, Undo};
use mui::{App, Elsewhere, Module, Rules};
use std::env::{self, VarError};
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// For the thread that only passes requests on to the workers, as the main thread does for the office.
const FRONT_STACK_BYTES: usize = 1024 * 1024;
/// Opens a ledger and runs scripts, as the main thread does.
const TRIAL_STACK_BYTES: usize = 8 * 1024 * 1024;
/// How often a program that has its records in PostgreSQL looks whether they are still its own. In halves of a second.
const WATCH: u32 = 10;
const WATCH_STACK_BYTES: usize = 1024 * 1024;
/// How long PostgreSQL may be silent.
const PATIENCE_SECS: u64 = 60;
const CUT_OFF: &str = "바꾸는 도중에 마당이 꺼졌습니다. 모듈과 자료를 바꾸기 전으로 되돌렸습니다.";

/// Fills an empty installation with something to try.
pub type Demo = fn(&mut Tx) -> Res<()>;

pub struct Program {
    /// How it is called on the command line.
    pub name: &'static str,
    /// Each after those that it builds on, `app_base` first.
    pub modules: Vec<Module>,
    /// What `--demo` puts into a new data folder.
    pub demo: Demo,
}

impl Program {
    /// Does what the command line and the environment say, until the server is stopped.
    pub fn main(&self) -> ExitCode {
        match self.run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                // A module can have many mistakes, one on each line.
                for line in error.to_string().lines() {
                    log("error", line);
                }
                ExitCode::FAILURE
            }
        }
    }

    fn run(&self) -> Res<()> {
        match config::read(&arguments()?, variable)? {
            Wish::Serve(config) => self.serve(&config),
            Wish::NewPassword(data) => self.new_password(&data),
            Wish::Tend(data, chore) => self.tend(&data, chore),
            Wish::Bundle(bundle) => self.bundle(&bundle),
            Wish::Store(wish) => self.store(&wish),
            Wish::Help => {
                let usage = format!("사용법: {}{}", self.name, config::USAGE);
                Ok(io::stdout().write_all(usage.as_bytes())?)
            }
        }
    }

    /// Makes one file of a module, and says what is in it.
    fn bundle(&self, wish: &Bundle) -> Res<()> {
        let names = standard::names_of(&self.modules)?;
        let base = Base {
            modules: &self.modules,
            names: &names,
        };
        let (folder, to) = (Path::new(&wish.folder), Path::new(&wish.to));
        let done = pack(&base, folder, &wish.others, to)?;
        Ok(io::stdout().write_all(told(&wish.to, &done).as_bytes())?)
    }

    /// Makes or checks the list of a store.
    fn store(&self, wish: &make::Wish) -> Res<()> {
        let names = standard::names_of(&self.modules)?;
        let base = Base {
            modules: &self.modules,
            names: &names,
        };
        let done = make(&base, wish)?;
        Ok(io::stdout().write_all(listed(wish, &done).as_bytes())?)
    }

    /// Starts, and starts again whenever the administrator has changed the modules. If the new start fails, the files become
    /// what they were, so that the work can go on.
    fn serve(&self, config: &Config) -> Res<()> {
        let home = home(&config.data)?;
        let folder = home.folder();
        let mut config = config.clone();
        let stop = StopFlag::new();
        let mut is_first = true;
        let mut undo: Option<Undo> = None;
        let mut failed: Option<String> = None;
        if manage::recover(&home)? {
            log(
                "error",
                "the last start was cut off, went back to the modules and the data from before",
            );
            failed = Some(CUT_OFF.to_string());
        }
        loop {
            let started = match self.start(&config, &home, failed.as_deref()) {
                Ok(started) => started,
                Err(error) => {
                    let Some(before) = undo.take() else {
                        return Err(error);
                    };
                    for line in error.to_string().lines() {
                        log("error", line);
                    }
                    log("error", "going back to the modules from before");
                    before.restore(&home)?;
                    failed = Some(error.user_message());
                    continue;
                }
            };
            if is_first && config.stops_with_stdin {
                stop.stop_at_end(io::stdin())?;
            }
            is_first = false;
            // The next start gets the same ports, and no permission from the command line: the administrator may have
            // deleted that module by then.
            config.approved.clear();
            config.office.port = started.office.address().port();
            if let (Some(door), Some(server)) = (&mut config.admin, &started.admin) {
                door.port = server.address().port();
            }
            if let (Some(door), Some(server)) = (&mut config.api, &started.api) {
                door.port = server.address().port();
            }
            if let (Some(door), Some(server)) = (&mut config.commerce, &started.commerce) {
                door.port = server.address().port();
            }
            let has_just_settled = undo.take().is_some() || failed.take().is_some();
            let app = started.app.admin();
            // From before the program was stopped.
            if !has_just_settled {
                undo = manage::settle(&app, folder)?;
            }
            if undo.is_none() {
                // From here on people work with what is there now.
                manage::changed(folder)?;
                let round = stop.below();
                started.run(self, &config, &round)?;
                if stop.is_stopped() || !manage::wants_restart(&app)? {
                    log("info", "stopped");
                    return Ok(());
                }
                log("info", "starting again for the modules");
                undo = manage::settle(&app, folder)?;
            } else {
                drop(started);
            }
            // The data folder is free once nobody has the ledger any more.
            drop(app);
            if let Some(before) = &undo
                && let Some(why) = before.has_failed()
            {
                log("error", "going back to the modules from before");
                before.restore(&home)?;
                failed = Some(why);
                undo = None;
            }
        }
    }

    /// First what can fail without a trace: a wrong option or a port in use must not leave a new data folder behind.
    fn start(&self, config: &Config, home: &Home, failed: Option<&str>) -> Res<Started> {
        let assets = Assets::load(&config.assets)?.with_page("index.html")?;
        let folder = home.folder();
        let loaded = self.load(folder, &config.approved)?;
        let mut channels = loaded.channels;
        channels.admin.elsewhere = way("업무 창구로", &config.office);
        channels.office.elsewhere = config
            .admin
            .as_ref()
            .and_then(|door| way("관리 창구로", door));
        let admin = match &config.admin {
            Some(door) => Some(Server::bind(
                serve::of_admin(door),
                Assets::load(&config.assets)?.with_page("admin.html")?,
            )?),
            None => None,
        };
        let office = Server::bind(serve::settings(&config.office), assets)?;
        let api = match &config.api {
            Some(door) => Some(Server::bind(serve::settings(door), Assets::none())?),
            None => None,
        };
        let commerce = match &config.commerce {
            Some(door) => Some(Server::bind(serve::settings(door), Assets::none())?),
            None => None,
        };
        if commerce.is_some() && !loaded.registry.has_model(member::MODEL) {
            return Err(Error::Invalid(
                "이 프로그램에는 고객 창구가 없어 --commerce-port를 쓸 수 없습니다.".to_string(),
            ));
        }
        loaded.approvals.save(folder)?;
        let db = match home.open(loaded.registry, Clock::system()) {
            Ok(db) => db,
            Err(error) => {
                loaded.approvals.put_back(folder)?;
                return Err(error);
            }
        };
        let news = db.news().to_vec();
        for note in &news {
            log("warning", &note.text);
        }
        manage::forget_trial(folder)?;
        let app = App::new(db, channels, Clock::system(), Rules::default());
        manage::agree(&app, &news)?;
        let password = variable("MADANG_ADMIN_PASSWORD")?;
        first_start::prepare(
            &app,
            folder,
            password.as_deref(),
            config.wants_demo.then_some(self.demo),
        )?;
        let own = standard::builtins(&self.modules)?;
        app.run(&Ctx::system(), |tx| {
            manage::tell(tx, &own, &loaded.files, failed)
        })?;
        look_at_evidence(&app);
        Ok(Started {
            app,
            office,
            admin,
            api,
            commerce,
        })
    }

    /// The modules of the program and those of the data folder, before anybody touches the data.
    fn load(&self, folder: &Path, approved: &[(String, String)]) -> Res<Loaded> {
        let names = standard::names_of(&self.modules)?;
        let base = Base {
            modules: &self.modules,
            names: &names,
        };
        let loaded = store::load(&base, folder, approved)?;
        for (level, line) in &loaded.news {
            log(level, line);
        }
        Ok(loaded)
    }

    fn new_password(&self, data: &Data) -> Res<()> {
        let home = home(data)?;
        let (db, loaded) = self.open_quietly(&home)?;
        let app = App::new(db, loaded, Clock::system(), Rules::default());
        first_start::replace(&app, home.folder())
    }

    /// Moves the records or looks through them.
    fn tend(&self, data: &Data, chore: Chore) -> Res<()> {
        let home = home(data)?;
        let folder = home.folder();
        let text = match chore {
            Chore::Check => {
                let (mut db, _) = self.open_quietly(&home)?;
                db.compare()?;
                db.audit()?;
                "자료가 모두 맞습니다.\n".to_string()
            }
            Chore::AfterRestore => {
                let (mut db, _) = self.open_quietly(&home)?;
                let count = db.run(&Ctx::system(), |tx| {
                    let connections = tx.close_connections()?;
                    let tokens = connections.saturating_add(directory::drop_tokens(tx)?);
                    Ok(tokens.saturating_add(member::drop_invites(tx)?))
                })?;
                format!(
                    "토큰과 고객 초대 {count}개를 없앴습니다. 연결을 다시 쓰려면 관리 창구에서 토큰을 새로 만드십시오.\n\
                     백업 뒤에 바꾼 비밀번호와 막은 계정도 옛것으로 돌아갔습니다. 사용자 목록을 확인하십시오.\n"
                )
            }
            Chore::MoveToPostgres => {
                // The files count until it is done, and so does what was left unfinished with them.
                manage::recover(&Home::new(folder, None))?;
                let now = Clock::system().now().iso_in(Zone::from_minutes(0)?);
                let now: String = now.chars().filter(|it| it.is_ascii_digit()).collect();
                let to = folder.join("backups");
                let to = to.as_path().join(format!("files-{now}"));
                let count = home.move_to_postgres(to.as_path())?;
                format!(
                    "레코드 {count}개를 PostgreSQL로 옮기고 견주었습니다. 이제 --database를 적어 시작하십시오.\n\
                     전의 파일은 {}에 있습니다.\n",
                    to.as_path().display()
                )
            }
            Chore::MoveToFiles => {
                manage::recover(&home)?;
                let count = home.move_to_files()?;
                format!(
                    "레코드 {count}개를 파일로 옮기고 견주었습니다. 이제 --database 없이 시작하십시오.\n\
                     데이터베이스의 자료는 지우지 않았습니다.\n"
                )
            }
        };
        Ok(io::stdout().write_all(text.as_bytes())?)
    }

    /// The records of an installation that is there already.
    fn open_quietly(&self, home: &Home) -> Res<(Db, mui::Channels)> {
        let folder = home.folder();
        if !folder.is_dir() {
            return Err(Error::Invalid(format!(
                "{}: 자료 폴더가 없습니다. --data로 알려 주십시오.",
                folder.display()
            )));
        }
        manage::recover(home)?;
        let loaded = self.load(folder, &[])?;
        let db = home.open(loaded.registry, Clock::system())?;
        Ok((db, loaded.channels))
    }
}

/// What doesn't fit is for a person to look at, and the work goes on. So does it if the looking itself fails.
fn look_at_evidence(app: &App) {
    match app.run(&Ctx::system(), check::all) {
        Ok(reports) => {
            for report in reports {
                let level = if report.troubles == 0 { "info" } else { "warn" };
                let (evidence, troubles) = (report.evidence, report.troubles);
                log(
                    level,
                    &format!("evidence: {evidence} checked, {troubles} troubles"),
                );
            }
        }
        Err(error) => log("error", &format!("evidence: not checked: {error}")),
    }
}

/// Ready to answer.
struct Started {
    app: App,
    office: Server,
    admin: Option<Server>,
    api: Option<Server>,
    commerce: Option<Server>,
}

impl Started {
    /// Answers until `stop`.
    fn run(self, program: &Program, config: &Config, stop: &StopFlag) -> Res<()> {
        let app = self.app;
        warn_if_open(&config.office, "");
        let (mut admin_thread, mut trial) = (None, None);
        let (tell, told) = channel();
        let mut watch = None;
        if config.data.database.is_some() {
            watch = Some(start_watch(app.admin(), stop, tell.clone())?);
        }
        let mut api_thread = None;
        if let Some(server) = self.api {
            let address = server.address();
            api_thread = Some(start_api(server, app.admin(), stop, tell.clone())?);
            log("info", &format!("connections at http://{address}/"));
        }
        let mut commerce_thread = None;
        if let Some(server) = self.commerce {
            let address = server.address();
            let customers = Customers::new(app.admin(), Clock::system(), Rules::default());
            commerce_thread = Some(start_commerce(server, customers, stop, tell.clone())?);
            log("info", &format!("customers at http://{address}/"));
        }
        if let (Some(server), Some(door)) = (self.admin, &config.admin) {
            warn_if_open(door, "the administration: ");
            let address = server.address();
            let admin = Arc::new(app.admin());
            let (ask, asked) = channel();
            // It may still be at it when the program is stopped, and nobody else may have the ledger after that.
            trial = Some(start_trial(program, config, Arc::clone(&admin), asked)?);
            admin_thread = Some(start_admin(server, admin, stop, tell, ask)?);
            log("info", &format!("administration at http://{address}/"));
        }
        log(
            "info",
            &format!("ready at http://{}/", self.office.address()),
        );
        let round = stop.clone();
        let answer = move |request: Request| serve::answer(&app, &request, &round, None);
        let ended = self.office.run(Box::new(answer), stop);
        // If this one has failed, the other must not go on alone.
        stop.stop();
        if let Some(thread) = admin_thread
            && thread.join().is_err()
        {
            return Err(Error::Bug("the administration has failed".to_string()));
        }
        if let Some(thread) = api_thread
            && thread.join().is_err()
        {
            return Err(Error::Bug(
                "the port of the connections has failed".to_string(),
            ));
        }
        if let Some(thread) = commerce_thread
            && thread.join().is_err()
        {
            return Err(Error::Bug(
                "the port of the customers has failed".to_string(),
            ));
        }
        if let Some(thread) = trial
            && thread.join().is_err()
        {
            log("error", "the try of a new version has failed");
        }
        if let Some(thread) = watch
            && thread.join().is_err()
        {
            return Err(Error::Bug(
                "the watch over PostgreSQL has failed".to_string(),
            ));
        }
        ended?;
        match told.try_recv() {
            Ok(error) => Err(error),
            Err(_) => Ok(()),
        }
    }
}

fn way(label: &str, door: &Door) -> Option<Elsewhere> {
    door.url.as_ref().map(|url| Elsewhere {
        label: label.to_string(),
        url: url.clone(),
    })
}

fn warn_if_open(door: &Door, which: &str) {
    if !door.bind.is_loopback() {
        log(
            "warn",
            &format!("{which}other machines can connect, and nothing on the way is encrypted"),
        );
    }
}

/// Answers at the port of the administration until `stop`. If it fails, the whole program ends, so that nobody believes it
/// is still there.
fn start_admin(
    server: Server,
    app: Arc<App>,
    stop: &StopFlag,
    tell: Sender<Error>,
    ask: Sender<()>,
) -> Res<JoinHandle<()>> {
    let stop = stop.clone();
    let thread = spawn_named("admin", FRONT_STACK_BYTES, move || {
        let round = stop.clone();
        let answer = move |request: Request| serve::answer(&app, &request, &round, Some(&ask));
        if let Err(error) = server.run(Box::new(answer), &stop) {
            let _ = tell.send(error);
        }
        stop.stop();
    })?;
    Ok(thread)
}

/// The same at the port of the connections.
fn start_api(
    server: Server,
    app: App,
    stop: &StopFlag,
    tell: Sender<Error>,
) -> Res<JoinHandle<()>> {
    let stop = stop.clone();
    let thread = spawn_named("api", FRONT_STACK_BYTES, move || {
        let answer = move |request: Request| connect::answer(&app, &request);
        if let Err(error) = server.run(Box::new(answer), &stop) {
            let _ = tell.send(error);
        }
        stop.stop();
    })?;
    Ok(thread)
}

/// The same at the port of the program in front of the customers.
fn start_commerce(
    server: Server,
    customers: Customers,
    stop: &StopFlag,
    tell: Sender<Error>,
) -> Res<JoinHandle<()>> {
    let stop = stop.clone();
    let thread = spawn_named("commerce", FRONT_STACK_BYTES, move || {
        let answer = move |request: Request| customers.answer(&request);
        if let Err(error) = server.run(Box::new(answer), &stop) {
            let _ = tell.send(error);
        }
        stop.stop();
    })?;
    Ok(thread)
}

/// Looks every few seconds whether PostgreSQL is there and the records are still ours, also while nobody works. A lost
/// connection is made again by that. If the records have become somebody else's, the program ends: only a new start can
/// read them again.
fn start_watch(app: App, stop: &StopFlag, tell: Sender<Error>) -> Res<JoinHandle<()>> {
    let stop = stop.clone();
    let thread = spawn_named("watch", WATCH_STACK_BYTES, move || {
        let mut rounds = 0_u32;
        while !stop.is_stopped() {
            thread::sleep(Duration::from_millis(500));
            rounds = rounds.wrapping_add(1);
            if !rounds.is_multiple_of(WATCH) {
                continue;
            }
            let look = app.run(&Ctx::system(), |tx| tx.count("res.company", Domain::All));
            if let Err(error) = look {
                log("error", &format!("the watch over PostgreSQL: {error}"));
                if app.is_lost() {
                    let _ = tell.send(error);
                    stop.stop();
                }
            }
        }
    })?;
    Ok(thread)
}

/// The first line of a file that only its owner can read.
fn password_in(file: &str) -> Res<String> {
    let wrong = |what: String| Error::Invalid(format!("{file}: {what}"));
    let about = fs::metadata(file).map_err(|error| wrong(error.to_string()))?;
    if about.permissions().mode() & 0o077 != 0 {
        return Err(wrong(
            "다른 사용자도 읽을 수 있는 비밀번호 파일은 쓰지 않습니다. chmod 600으로 막으십시오."
                .to_string(),
        ));
    }
    let text = fs::read_to_string(file).map_err(|error| wrong(error.to_string()))?;
    Ok(text.lines().next().unwrap_or_default().to_string())
}

fn home(data: &Data) -> Res<Home> {
    let folder = Path::new(&data.folder);
    let Some(database) = &data.database else {
        return Ok(Home::new(folder, None));
    };
    let password = match &database.password_file {
        Some(file) => password_in(file)?,
        None => variable("MADANG_DATABASE_PASSWORD")?.unwrap_or_default(),
    };
    if password.is_empty() {
        return Err(Error::Invalid(
            "PostgreSQL의 비밀번호가 없습니다. --database-password-file이나 MADANG_DATABASE_PASSWORD로 알려 주십시오."
                .to_string(),
        ));
    }
    let place = PostgresPlace {
        address: database.address,
        user: database.user.clone(),
        database: database.name.clone(),
        password,
        application: "madang".to_string(),
        patience_secs: PATIENCE_SECS,
    };
    Ok(Home::new(folder, Some(place)))
}

/// Tries new versions of modules, one after the other, until nobody can ask any more.
fn start_trial(
    program: &Program,
    config: &Config,
    app: Arc<App>,
    asked: Receiver<()>,
) -> Res<JoinHandle<()>> {
    let modules = program.modules.clone();
    let folder = PathBuf::from(&config.data.folder);
    let thread = spawn_named("trial", TRIAL_STACK_BYTES, move || {
        let mut is_first = true;
        // Whoever asked before the last start was cut off still waits.
        while is_first || asked.recv().is_ok() {
            is_first = false;
            if !matches!(manage::wants_trial(&app), Ok(true)) {
                continue;
            }
            let done = try_out(&app, &modules, folder.as_path());
            if let Err(error) = done {
                log("error", &format!("modules: {error}"));
            }
        }
    })?;
    Ok(thread)
}

fn try_out(app: &App, modules: &[Module], folder: &Path) -> Res<()> {
    let names = standard::names_of(modules)?;
    let base = Base {
        modules,
        names: &names,
    };
    manage::try_new_versions(app, &base, folder)
}

fn arguments() -> Res<Vec<String>> {
    let mut arguments = Vec::new();
    for argument in env::args_os().skip(1) {
        let text = argument.into_string();
        arguments.push(text.map_err(|_| unreadable("옵션"))?);
    }
    Ok(arguments)
}

fn variable(name: &str) -> Res<Option<String>> {
    match env::var(name) {
        Ok(value) => Ok(Some(value)),
        Err(VarError::NotPresent) => Ok(None),
        Err(VarError::NotUnicode(_)) => Err(unreadable(name)),
    }
}

fn unreadable(what: &str) -> Error {
    Error::Invalid(format!(
        "{what}의 글자를 읽을 수 없습니다. UTF-8로 적으십시오."
    ))
}

fn told(to: &str, done: &Packed) -> String {
    let mut text = format!("{to}: {}바이트\nSHA-256: {}\n", done.size, done.sha256);
    for (title, lines) in [
        ("필요한 권한", &done.permissions),
        ("읽는 차례", &done.files),
        ("묶음에 넣지 않은 것", &done.left),
    ] {
        if !lines.is_empty() {
            text.push_str(&format!("{title}:\n  {}\n", lines.join("\n  ")));
        }
    }
    text
}

fn listed(wish: &make::Wish, done: &Made) -> String {
    let what = match (wish.only_looks, done.is_changed) {
        (true, _) => "목록이 파일과 맞습니다.",
        (false, true) => "목록을 고쳤습니다.",
        (false, false) => "바뀐 것이 없어 목록을 그대로 두었습니다.",
    };
    let lines = done.lines.join("\n  ");
    format!("{what} 개정 {}\n  {lines}\n", done.revision)
}
