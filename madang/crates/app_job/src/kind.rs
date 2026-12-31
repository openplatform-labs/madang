//! What a piece of work costs money for: material, labor, work of others, expenses.

use crate::{MANAGER, USER, WRITERS};
use mbase::Res;
use mkernel::*;

pub(crate) const MODEL: &str = "job.kind";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let mut model = b
        .model(MODEL, "비목")
        .field("name", text("이름").required())
        .field("sequence", integer("순서").default(10))
        .field("active", boolean("사용").default(true))
        .order("sequence, id")
        .unique(&["name"], "'이름'이 같은 비목이 이미 있습니다.")
        .permit(USER, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All);
    for group in WRITERS {
        model = model.permit(group, "r", Domain::All);
    }
    model.done()
}

pub(crate) fn seed(tx: &mut Tx) -> Res<()> {
    let kinds = ["재료비", "노무비", "외주비", "경비"];
    for (place, name) in kinds.iter().enumerate() {
        let sequence = place.saturating_add(1).saturating_mul(10);
        let vals = vals! { "name" => *name, "sequence" => sequence };
        tx.seed(
            &format!("job.kind/{}", place.saturating_add(1)),
            MODEL,
            vals,
        )?;
    }
    Ok(())
}
