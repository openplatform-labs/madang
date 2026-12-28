//! What the server answers besides the files of the screen, which `mhttp` sends itself. It also checks the host, the
//! origin and the marks of a POST before a request comes here.

use crate::api;
use crate::config::Door;
use mbase::platform::log;
use mhttp::{Method, Request, Response, StopFlag};
use mkernel::{Channel, Ctx, Domain};
use mpackage::manage;
use mpackage::market::ADDRESS;
use mui::App;
use std::net::SocketAddr;
use std::sync::mpsc::Sender;

pub fn settings(door: &Door) -> mhttp::Config {
    let mut settings = mhttp::Config::new(SocketAddr::new(door.bind, door.port));
    settings.hosts.extend(door.hosts.iter().cloned());
    settings
}

/// The browser of the administrator reads the stores of modules, since the program itself speaks no HTTPS.
pub fn of_admin(door: &Door) -> mhttp::Config {
    let mut settings = settings(door);
    settings.fetches = ADDRESS.to_string();
    settings
}

/// `app` is the channel behind the door that the request came in by.
/// Whoever changes the modules there may ask for a new start, and `round` ends for it.
/// `trial` gets a word when somebody waits for the try of a new version.
pub fn answer(
    app: &App,
    request: &Request,
    round: &StopFlag,
    trial: Option<&Sender<()>>,
) -> Response {
    match (request.method, request.path.as_str()) {
        (Method::Post, "/a2ui") => {
            let response = app.respond(request);
            if app.channel() == Channel::Admin {
                match manage::wants_restart(app) {
                    Ok(true) => round.stop(),
                    Ok(false) => {}
                    Err(error) => log("error", &format!("modules: {error}")),
                }
                match (trial, manage::wants_trial(app)) {
                    // Nobody listens any more when the program ends.
                    (Some(trial), Ok(true)) => drop(trial.send(())),
                    (_, Err(error)) => log("error", &format!("modules: {error}")),
                    _ => {}
                }
            }
            response
        }
        (Method::Get, "/health") => health(app),
        // At the other port there is no such address.
        (Method::Post, path) if app.channel() == Channel::Admin => {
            match path.strip_prefix("/api") {
                Some(path) => api::answer(app, path, request),
                None => Response::text(404, "찾는 주소가 없습니다.\n"),
            }
        }
        _ => Response::text(404, "찾는 주소가 없습니다.\n"),
    }
}

/// Waits for its turn at the database like any other request. So it also notices one that never ends.
fn health(app: &App) -> Response {
    let companies = app.run(&Ctx::system(), |tx| tx.count("res.company", Domain::All));
    match companies {
        Ok(_) => Response::text(200, "ok\n"),
        Err(error) => {
            log("error", &format!("health: {error}"));
            Response::text(503, "자료를 읽을 수 없습니다.\n")
        }
    }
}
