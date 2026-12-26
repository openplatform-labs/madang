//! Runs the standard application with the approval extension.

use mbase::{Error, Res};
use mkernel::{Tx, field, vals};
use mprogram::{Program, standard};
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut modules = standard::MODULES.to_vec();
    modules.push(approval::MODULE);
    Program {
        name: "approval_program",
        modules,
        demo: load_demo,
    }
    .main()
}

fn load_demo(tx: &mut Tx) -> Res<()> {
    standard::load_demo(tx)?;
    // Browser case 01 needs a partner editor without a sales role.
    let groups = tx.search("res.groups", field("code").eq("base.partner_manager"))?;
    if groups.len() != 1 {
        return Err(Error::Bug(
            "거래처 관리 그룹이 하나여야 합니다.".to_string(),
        ));
    }
    tx.seed(
        "approval_demo.partner_editor",
        "res.users",
        vals! { "name" => "거래처 시험 담당", "login" => "approval_partner", "group_ids" => groups },
    )?;
    Ok(())
}
