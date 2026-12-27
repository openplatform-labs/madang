//! A program from its modules to its end.

use crate::config::{self, Config, Door, Wish};
use crate::{first_start, serve, standard};
use mbase::platform::{log, spawn_named};
use mbase::{Clock, Error, Res};
use mhttp::{Assets, Request, Server, StopFlag};
use mkernel::{Db, Tx};
use mpackage::declare::Base;
use mpackage::store::{self, Loaded};
use mui::{App, Elsewhere, Module, Rules};
use std::env::{self, VarError};
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

/// For the thread that only passes requests on to the workers, as the main thread does for the office.
const FRONT_STACK_BYTES: usize = 1024 * 1024;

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
            Wish::Help => {
                let usage = format!("사용법: {}{}", self.name, config::USAGE);
                Ok(io::stdout().write_all(usage.as_bytes())?)
            }
        }
    }

    /// First what can fail without a trace: a wrong option or a port in use must not leave a new data folder behind.
    fn serve(&self, config: &Config) -> Res<()> {
        let assets = Assets::load(&config.assets)?.with_page("index.html")?;
        let folder = Path::new(&config.data);
        let loaded = self.load(folder, &config.approved)?;
        let mut channels = loaded.channels;
        channels.admin.elsewhere = way("업무 창구로", &config.office);
        channels.office.elsewhere = config
            .admin
            .as_ref()
            .and_then(|door| way("관리 창구로", door));
        let admin_server = match &config.admin {
            Some(door) => Some(Server::bind(
                serve::settings(door),
                Assets::load(&config.assets)?.with_page("admin.html")?,
            )?),
            None => None,
        };
        let server = Server::bind(serve::settings(&config.office), assets)?;
        loaded.approvals.save(folder)?;
        let db = match Db::open(folder, loaded.registry, Clock::system()) {
            Ok(db) => db,
            Err(error) => {
                loaded.approvals.put_back(folder)?;
                return Err(error);
            }
        };
        let app = App::new(db, channels, Clock::system(), Rules::default());
        let password = variable("MADANG_ADMIN_PASSWORD")?;
        first_start::prepare(
            &app,
            folder,
            password.as_deref(),
            config.wants_demo.then_some(self.demo),
        )?;
        let stop = StopFlag::new();
        if config.stops_with_stdin {
            stop.stop_at_end(io::stdin())?;
        }
        warn_if_open(&config.office, "");
        let mut admin_thread = None;
        let (tell, told) = channel();
        if let (Some(server), Some(door)) = (admin_server, &config.admin) {
            warn_if_open(door, "the administration: ");
            let address = server.address();
            admin_thread = Some(start_admin(server, app.admin(), &stop, tell)?);
            log("info", &format!("administration at http://{address}/"));
        }
        log("info", &format!("ready at http://{}/", server.address()));
        let answer = move |request: Request| serve::answer(&app, &request);
        let ended = server.run(Box::new(answer), &stop);
        // If this one has failed, the other must not go on alone.
        stop.stop();
        if let Some(thread) = admin_thread
            && thread.join().is_err()
        {
            return Err(Error::Bug("the administration has failed".to_string()));
        }
        ended?;
        if let Ok(error) = told.try_recv() {
            return Err(error);
        }
        log("info", "stopped");
        Ok(())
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
        let loaded = self.load(folder, &[])?;
        let db = Db::open(folder, loaded.registry, Clock::system())?;
        let app = App::new(db, loaded.channels, Clock::system(), Rules::default());
        first_start::replace(&app, folder)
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
    app: App,
    stop: &StopFlag,
    tell: Sender<Error>,
) -> Res<JoinHandle<()>> {
    let stop = stop.clone();
    let thread = spawn_named("admin", FRONT_STACK_BYTES, move || {
        let answer = move |request: Request| serve::answer(&app, &request);
        if let Err(error) = server.run(Box::new(answer), &stop) {
            let _ = tell.send(error);
        }
        stop.stop();
    })?;
    Ok(thread)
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
