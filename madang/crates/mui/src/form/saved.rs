//! Which forms were saved, and as which record. The browser keeps a form over a new login and a restart, so after a lost
//! answer the user presses again, and that must not make a second record. It is written together with the record.

use mbase::Res;
use mkernel::{Builder, Tx, field, integer, text, vals};

const MODEL: &str = "ui.saved_form";
/// Nobody presses again after so many others were saved.
const KEPT: i64 = 5_000;

#[derive(Debug, Clone, PartialEq)]
pub struct SavedForm {
    pub id: i64,
    /// Of what was in it.
    pub digest: String,
}

pub fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "저장한 화면")
        .field("name", text("이름").required().indexed())
        .field("res_id", integer("번호"))
        .field("digest", text("내용의 지문"))
        .title("name")
        .unique(&["name"], "이미 저장한 화면입니다.")
        .done()
}

pub fn find(tx: &mut Tx, name: &str) -> Res<Option<SavedForm>> {
    tx.sudo(|tx| {
        let Some(own) = tx.find(MODEL, field("name").eq(name))? else {
            return Ok(None);
        };
        Ok(Some(SavedForm {
            id: tx.int(MODEL, own, "res_id")?,
            digest: tx.text(MODEL, own, "digest")?,
        }))
    })
}

pub fn keep(tx: &mut Tx, name: &str, saved: SavedForm) -> Res<()> {
    tx.sudo(|tx| {
        let vals = vals! { "name" => name, "res_id" => saved.id, "digest" => saved.digest };
        let own = tx.create(MODEL, vals)?;
        let old = own.saturating_sub(KEPT);
        if tx.exists(MODEL, old)? {
            tx.delete(MODEL, &[old])?;
        }
        Ok(())
    })
}
