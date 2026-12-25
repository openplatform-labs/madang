//! What the server answers besides the files of the screen, which `mhttp` sends itself. It also checks the host, the
//! origin and the marks of a POST before a request comes here.

use crate::config::Config;
use mbase::platform::log;
use mhttp::{Method, Request, Response};
use mkernel::{Ctx, Domain};
use mui::App;
use std::net::SocketAddr;

pub fn settings(config: &Config) -> mhttp::Config {
    let mut settings = mhttp::Config::new(SocketAddr::new(config.bind, config.port));
    settings.hosts.extend(config.hosts.iter().cloned());
    settings
}

pub fn answer(app: &App, request: &Request) -> Response {
    match (request.method, request.path.as_str()) {
        (Method::Post, "/a2ui") => app.respond(request),
        (Method::Get, "/health") => health(app),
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
