//! Madang with the modules that come with it. README.md says how to run it, and `mprogram` does the work.

use mprogram::{Program, standard};
use std::process::ExitCode;

fn main() -> ExitCode {
    Program {
        name: "madang",
        modules: standard::MODULES.to_vec(),
        demo: standard::load_demo,
    }
    .main()
}
