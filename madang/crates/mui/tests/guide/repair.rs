//! Repairs, for the rental module that knows nothing about them.

use mbase::{Error, Res};
use mkernel::*;

pub fn register(b: &mut Builder) -> Res<()> {
    b.model("repair.job", "수리")
        .field(
            "item_id",
            many2one("장비", "rental.item")
                .required()
                .on_delete_cascade(),
        )
        .field("note", multiline("내용"))
        .field("is_open", boolean("진행 중").default(true))
        .permit("rental.clerk", "cru", Domain::All)
        .done()?;
    b.extend("rental.item")
        .field("job_ids", one2many("수리", "repair.job", "item_id"))
        .field(
            "is_broken",
            boolean("고장")
                .compute(is_broken, &["job_ids.is_open"])
                .stored(),
        )
        .done()?;
    b.extend("rental.loan")
        .before("hand_out", refuse_broken)
        .on_change(&["state"], inspect_returned)
        .done()
}

fn is_broken(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut is_broken = false;
        for job in tx.links("rental.item", *id, "job_ids")? {
            is_broken |= tx.flag("repair.job", job, "is_open")?;
        }
        tx.assign("rental.item", *id, "is_broken", is_broken)?;
    }
    Ok(())
}

fn refuse_broken(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        for item in tx.links("rental.loan", *id, "line_ids.item_id")? {
            if tx.flag("rental.item", item, "is_broken")? {
                let name = tx.label("rental.item", item)?;
                return Err(Error::Invalid(format!("'{name}'은(는) 수리 중입니다.")));
            }
        }
    }
    Ok(())
}

/// Whatever comes back is looked at before it goes out again.
fn inspect_returned(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text("rental.loan", *id, "state")? != "done" {
            continue;
        }
        for item in tx.links("rental.loan", *id, "line_ids.item_id")? {
            tx.create(
                "repair.job",
                vals! { "item_id" => item, "note" => "반납 점검" },
            )?;
        }
    }
    Ok(())
}
