//! The smallest module that writes to people outside and hears from them. `tests/letters.mjs` runs it with a connector that
//! only pretends, and kills it again and again.
//! `LETTERS_TOKEN=FILE cargo run --example letters -- --demo --data FOLDER --api-port 8902` puts the token into a new file.

#[path = "../../tests/program/letters.rs"]
mod letters;

use mbase::{Error, Res};
use mkernel::Tx;
use mprogram::Program;
use std::fs::OpenOptions;
use std::io::Write;
use std::process::ExitCode;

fn main() -> ExitCode {
    Program {
        name: "letters",
        modules: vec![app_base::MODULE, letters::MODULE, mpackage::manage::MODULE],
        demo: load_demo,
    }
    .main()
}

fn load_demo(tx: &mut Tx) -> Res<()> {
    let token = letters::load(tx)?;
    let file = std::env::var("LETTERS_TOKEN").map_err(|_| {
        Error::Invalid("LETTERS_TOKEN에 토큰을 넣을 새 파일을 적으십시오.".to_string())
    })?;
    let mut file = OpenOptions::new().write(true).create_new(true).open(file)?;
    Ok(file.write_all(token.as_bytes())?)
}
