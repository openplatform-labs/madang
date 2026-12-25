//! The program: it puts the modules together, opens the data and answers browsers. README.md says how to run it.

mod config;
mod first_start;
mod modules;
mod serve;

use config::{Config, Wish};
use mbase::platform::log;
use mbase::{Clock, Error, Res};
use mhttp::{Assets, Request, Server, StopFlag};
use mkernel::Db;
use mui::{App, Rules};
use std::env::{self, VarError};
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log("error", &error.to_string());
            ExitCode::FAILURE
        }
    }
}

fn run() -> Res<()> {
    match config::read(&arguments()?, variable)? {
        Wish::Serve(config) => serve(&config),
        Wish::NewPassword(folder) => new_password(&folder),
        Wish::Help => Ok(io::stdout().write_all(config::USAGE.as_bytes())?),
    }
}

/// First what can fail without a trace: a wrong option or a port in use must not leave a new data folder behind.
fn serve(config: &Config) -> Res<()> {
    let assets = Assets::load(&config.assets)?;
    let (registry, views) = mui::declare(modules::ALL)?;
    let server = Server::bind(serve::settings(config), assets)?;
    let folder = Path::new(&config.data);
    let db = Db::open(folder, registry, Clock::system())?;
    let app = App::new(db, views, Clock::system(), Rules::default());
    let password = variable("MADANG_ADMIN_PASSWORD")?;
    first_start::prepare(&app, folder, password.as_deref(), config.wants_demo)?;
    let stop = StopFlag::new();
    if config.stops_with_stdin {
        stop.stop_at_end(io::stdin())?;
    }
    if !config.bind.is_loopback() {
        log(
            "warn",
            "other machines can connect, and nothing on the way is encrypted",
        );
    }
    log("info", &format!("ready at http://{}/", server.address()));
    let answer = move |request: Request| serve::answer(&app, &request);
    server.run(Box::new(answer), &stop)?;
    log("info", "stopped");
    Ok(())
}

fn new_password(folder: &str) -> Res<()> {
    let folder = Path::new(folder);
    if !folder.is_dir() {
        return Err(Error::Invalid(format!(
            "{}: 자료 폴더가 없습니다. --data로 알려 주십시오.",
            folder.display()
        )));
    }
    let (registry, views) = mui::declare(modules::ALL)?;
    let db = Db::open(folder, registry, Clock::system())?;
    let app = App::new(db, views, Clock::system(), Rules::default());
    first_start::replace(&app, folder)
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
