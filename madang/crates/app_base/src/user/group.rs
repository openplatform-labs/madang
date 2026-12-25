//! What a group is for and who is in it. The kernel knows only names and codes.

use super::admin::members;
use crate::SYSTEM;
use crate::rail::USERS;
use mbase::Res;
use mkernel::*;
use mui::*;

const MODEL: &str = "res.groups";

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .field("note", text("하는 일"))
        .field(
            "people",
            many2many("사람", super::MODEL)
                .compute(people, &["code"])
                .reads(&[super::MODEL, "res.groups"])
                .groups(&[SYSTEM]),
        )
        .field(
            "access_ids",
            one2many("허용하는 일", "ir.access", "group_id").groups(&[SYSTEM]),
        )
        .done()
}

fn people(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let code = tx.text(MODEL, *id, "code")?;
        let people = members(tx, &code)?;
        tx.assign(MODEL, *id, "people", people)?;
    }
    Ok(())
}

/// Says what the groups of a module are for. Words that an administrator has written stay.
pub fn explain_groups(tx: &mut Tx, notes: &[(&str, &str)]) -> Res<()> {
    for (code, note) in notes {
        let group = tx.xid(&format!("group/{code}"))?;
        if tx.text(MODEL, group, "note")?.is_empty() {
            tx.set(MODEL, group, "note", *note)?;
        }
    }
    Ok(())
}

pub(super) fn screens(s: &mut Screens) {
    s.detail(MODEL, "note");
    s.list(
        ListView::new(MODEL, "그룹")
            .stage(USERS)
            .groups(&[SYSTEM])
            .columns(&["name", "note"])
            .column(Column::new("people").hide_narrow())
            .no_new_button(),
    );
    s.form(
        FormView::new(MODEL)
            .section(
                Section::new("main", "그룹")
                    .fields(&["name"])
                    .item(Item::new("code").readonly())
                    .item(Item::new("note").wide())
                    .item(Item::new("people").wide())
                    .item(Item::new("implied_ids").wide()),
            )
            .lines(
                Lines::new("access_ids", "허용하는 일")
                    .columns(&["what", "acts"])
                    .readonly()
                    .empty("이 그룹만으로 더 할 수 있는 일은 없습니다."),
            )
            .no_create()
            .no_copy()
            .no_delete(),
    );
}
