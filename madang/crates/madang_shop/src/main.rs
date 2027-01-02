//! The site where customers order by themselves. It stands in front of Madang and has nothing of its own: `mshop` does the
//! work, and `crates/mshop/API.md` says how to run it.

use std::process::ExitCode;

fn main() -> ExitCode {
    mshop::start()
}
