//! Runs the standard application with the manufacturing extension.

use mbase::Res;
use mkernel::Tx;
use mprogram::{Program, standard};
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut modules = standard::MODULES.to_vec();
    modules.push(manufacturing::MODULE);
    Program {
        name: "manufacturing_program",
        modules,
        demo,
    }
    .main()
}

fn demo(tx: &mut Tx) -> Res<()> {
    standard::load_demo(tx)?;
    tx.seed_once("manufacturing.demo", manufacturing::demo::load)
}
