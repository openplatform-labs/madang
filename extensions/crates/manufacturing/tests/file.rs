//! The same module as a file. What it does is for the acceptance test. Here it only has to be one that a program takes.

use mbase::{Error, Res};
use mpackage::declare::{Base, load};
use mprogram::standard;

const FILE: &str = include_str!("../../../packages/manufacturing.mod");

#[test]
fn a_program_takes_the_file() -> Res<()> {
    let names = standard::names_of(standard::MODULES)?;
    let base = Base {
        modules: standard::MODULES,
        names: &names,
    };
    match load(&base, &[FILE.to_string()]) {
        Ok((registry, _)) => {
            assert!(registry.has_model("manufacturing.work"));
            Ok(())
        }
        Err(faults) => {
            let lines: Vec<String> = faults.iter().map(|fault| fault.to_string()).collect();
            Err(Error::Invalid(lines.join("\n")))
        }
    }
}
