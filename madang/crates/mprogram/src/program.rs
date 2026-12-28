//! A program from its modules to its end.

use crate::config::{self, Bundle, Config, Door, Wish};
use crate::{first_start, serve, standard};
use mbase::platform::{log, spawn_named};
use mbase::{Clock, Error, Res};
use mhttp::{Assets, Request, Server, StopFlag};
use mkernel::{Ctx, Db, Tx};
use mpackage::declare::Base;
use mpackage::manage;
use mpackage::market::make::{self, Made, make};
use mpackage::pack::{Packed, pack};
use mpackage::store::{self, Loaded, Undo};
use mui::{App, Elsewhere, Module, Rules};
use std::env::{self, VarError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

/// For the thread that only passes requests on to the workers, as the main thread does for the office.
const FRONT_STACK_BYTES: usize = 1024 * 1024;
/// Opens a ledger and runs scripts, as the main thread does.
const TRIAL_STACK_BYTES: usize = 8 * 1024 * 1024;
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
            Wish::NewPassword(folder) => self.new_password(&folder),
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
        let folder = Path::new(&config.data);
        let mut config = config.clone();
        let stop = StopFlag::new();
        let mut is_first = true;
        let mut undo: Option<Undo> = None;
        let mut failed: Option<String> = None;
        if manage::recover(folder)? {
            log(
                "error",
                "the last start was cut off, went back to the modules and the data from before",
            );
            failed = Some(CUT_OFF.to_string());
        }
        loop {
            let started = match self.start(&config, failed.as_deref()) {
                Ok(started) => started,
                Err(error) => {
                    let Some(before) = undo.take() else {
                        return Err(error);
                    };
                    for line in error.to_string().lines() {
                        log("error", line);
                    }
                    log("error", "going back to the modules from before");
                    before.restore(folder)?;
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
                before.restore(folder)?;
                failed = Some(why);
                undo = None;
            }
        }
    }

    /// First what can fail without a trace: a wrong option or a port in use must not leave a new data folder behind.
    fn start(&self, config: &Config, failed: Option<&str>) -> Res<Started> {
        let assets = Assets::load(&config.assets)?.with_page("index.html")?;
        let folder = Path::new(&config.data);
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
        loaded.approvals.save(folder)?;
        let db = match Db::open(folder, loaded.registry, Clock::system()) {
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
        Ok(Started { app, office, admin })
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

    fn new_password(&self, folder: &str) -> Res<()> {
        let folder = Path::new(folder);
        if !folder.is_dir() {
            return Err(Error::Invalid(format!(
                "{}: 자료 폴더가 없습니다. --data로 알려 주십시오.",
                folder.display()
            )));
        }
        manage::recover(folder)?;
        let loaded = self.load(folder, &[])?;
        let db = Db::open(folder, loaded.registry, Clock::system())?;
        let app = App::new(db, loaded.channels, Clock::system(), Rules::default());
        first_start::replace(&app, folder)
    }
}

/// Ready to answer.
struct Started {
    app: App,
    office: Server,
    admin: Option<Server>,
}

impl Started {
    /// Answers until `stop`.
    fn run(self, program: &Program, config: &Config, stop: &StopFlag) -> Res<()> {
        let app = self.app;
        warn_if_open(&config.office, "");
        let (mut admin_thread, mut trial) = (None, None);
        let (tell, told) = channel();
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
        if let Some(thread) = trial
            && thread.join().is_err()
        {
            log("error", "the try of a new version has failed");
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

/// Tries new versions of modules, one after the other, until nobody can ask any more.
fn start_trial(
    program: &Program,
    config: &Config,
    app: Arc<App>,
    asked: Receiver<()>,
) -> Res<JoinHandle<()>> {
    let modules = program.modules.clone();
    let folder = PathBuf::from(&config.data);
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
