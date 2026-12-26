//! A small trade on top of `app_base`: an order with taxes, its delivery and its bills, and inspection as a later module.
//! It shows how the parts of a business module fit together, and `web/test/e2e-trade.mjs` tries it in a browser.
//! It runs like the program itself: `cargo run --example trade -- --demo --data FOLDER`.

#[path = "../../src/api.rs"]
mod api;
mod bill;
mod check;
#[path = "../../src/config.rs"]
mod config;
mod delivery;
#[path = "../../src/first_start.rs"]
mod first_start;
mod modules;
mod order;
mod screens;
#[path = "../../src/serve.rs"]
mod serve;

use config::{Config, Wish};
use mbase::platform::log;
use mbase::{Clock, Res};
use mhttp::{Assets, Request, Server, StopFlag};
use mkernel::Db;
use mui::{App, Rules};
use std::path::Path;

fn main() -> Res<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match config::read(&args, |name| Ok(std::env::var(name).ok()))? {
        Wish::Serve(config) => serve(&config),
        Wish::NewPassword(folder) => first_start::replace(&open(&folder)?, Path::new(&folder)),
        Wish::Help => {
            println!("{}", config::USAGE);
            Ok(())
        }
    }
}

fn open(folder: &str) -> Res<App> {
    let (registry, views) = mui::declare(modules::ALL)?;
    let db = Db::open(Path::new(folder), registry, Clock::system())?;
    Ok(App::new(db, views, Clock::system(), Rules::default()))
}

fn serve(config: &Config) -> Res<()> {
    let assets = Assets::load(&config.assets)?;
    let server = Server::bind(serve::settings(&config.office), assets)?;
    let app = open(&config.data)?;
    let password = std::env::var("MADANG_ADMIN_PASSWORD").ok();
    first_start::prepare(
        &app,
        Path::new(&config.data),
        password.as_deref(),
        config.wants_demo,
    )?;
    log("info", &format!("ready at http://{}/", server.address()));
    let answer = move |request: Request| serve::answer(&app, &request);
    server.run(Box::new(answer), &StopFlag::new())
}
