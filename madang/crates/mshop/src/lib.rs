//! The program in front of the customers. A browser talks to it, and it talks to the port for customers of Madang. It has no
//! data and no key: whatever it gets, it gets with the token of somebody who has logged in. See API.md.

pub mod config;
pub mod door;
pub mod memory;
mod pages;
pub mod screens;
pub mod upstream;

use config::{Config, Wish};
use door::Door;
use mbase::Res;
use mbase::platform::log;
use memory::Memory;
use mhttp::{Assets, Method, Request, Response, Server, StopFlag};
use screens::Screens;
use std::io::{self, Write};
use std::net::{Ipv4Addr, SocketAddr};
use std::process::ExitCode;
use upstream::Upstream;

/// What the program does. Rattle takes a `main` of a library for that of the program, so it has another name.
pub fn start() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log("error", &error.to_string());
            ExitCode::FAILURE
        }
    }
}

fn run() -> Res<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let config = match config::read(&args)? {
        Wish::Serve(config) => config,
        Wish::Help => return Ok(io::stdout().write_all(config::USAGE.as_bytes())?),
    };
    let stop = StopFlag::new();
    let server = Server::bind(settings(&config), assets(&config)?)?;
    let site = Site::new(&config)?;
    log("info", &format!("ready at http://{}/", server.address()));
    if config.stops_with_stdin {
        stop.stop_at_end(io::stdin())?;
    }
    server.run(
        Box::new(move |request: Request| site.answer(&request)),
        &stop,
    )
}

/// The page and the look of the company. What its own folder doesn't have stays as it comes.
pub fn assets(config: &Config) -> Res<Assets> {
    let assets = Assets::load(&config.web)?;
    match config.face_part("face") {
        Some(folder) => assets.with_folder(&folder, "/face/"),
        None => Ok(assets),
    }
}

pub fn settings(config: &Config) -> mhttp::Config {
    let bind = SocketAddr::from((Ipv4Addr::LOCALHOST, config.port));
    let mut settings = mhttp::Config::new(bind);
    settings.hosts.extend(config.host.iter().cloned());
    // They only wait for Madang, so there may be more of them than it has itself.
    settings.workers = 24;
    settings.queue = 400;
    settings.connections = 1000;
    settings.body_bytes = 256 * 1024;
    settings
}

/// What a browser gets besides the files.
pub struct Site {
    door: Door,
    screens: Screens,
}

impl Site {
    pub fn new(config: &Config) -> Res<Site> {
        let madang = SocketAddr::from((Ipv4Addr::LOCALHOST, config.madang));
        Ok(Site {
            door: Door {
                madang: Upstream::new(madang, &config.code),
                memory: Memory::default(),
                is_https: config.is_https,
                is_behind_proxy: config.host.is_some(),
            },
            screens: Screens::load(&config.web, config.face.as_deref())?,
        })
    }

    pub fn answer(&self, request: &Request) -> Response {
        match (request.method, request.path.as_str()) {
            (Method::Post, "/a2ui") => pages::answer(&self.door, &self.screens, request),
            (Method::Get, "/health") => Response::text(200, "ok\n"),
            (Method::Get, path) if path.starts_with("/evidence/") => {
                let order = path.strip_prefix("/evidence/").unwrap_or_default();
                pages::file(&self.door, request, order)
            }
            _ => Response::text(404, "찾는 주소가 없습니다.\n"),
        }
    }
}
