//! A small trade on top of `app_base`: an order with taxes, its delivery and its bills, and inspection as a later module.
//! It shows how the parts of a business module fit together, and `web/test/e2e-trade.mjs` tries it in a browser.
//! It runs like the program itself: `cargo run --example trade -- --demo --data FOLDER`.

mod bill;
mod check;
mod delivery;
mod modules;
mod order;
mod screens;

use mprogram::Program;
use std::process::ExitCode;

fn main() -> ExitCode {
    Program {
        name: "trade",
        modules: modules::ALL.to_vec(),
        demo: modules::load_demo,
    }
    .main()
}
