//! Madang with one more module.

use mbase::Res;
use mkernel::Tx;
use mprogram::{Program, standard};
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut modules = standard::MODULES.to_vec();
    modules.push(delivery_hint::MODULE);
    Program {
        name: "example",
        modules,
        demo: load_demo,
    }
    .main()
}

fn load_demo(tx: &mut Tx) -> Res<()> {
    standard::load_demo(tx)?;
    delivery_hint::load_demo(tx)
}
