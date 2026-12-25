//! Why a chance was lost.

use crate::{MANAGER, OWN, SETUP};
use mbase::Res;
use mkernel::*;
use mui::*;

pub const MODEL: &str = "crm.lost_reason";

const REASONS: [&str; 6] = [
    "가격이 맞지 않음",
    "다른 회사를 선택",
    "예산이 없음",
    "필요가 없어짐",
    "조건이 맞지 않음",
    "연락이 끊김",
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "실주 사유")
        .field("name", text("이름").required())
        .field("sequence", integer("순서").default(100))
        .field("active", boolean("사용").default(true))
        .order("sequence, name")
        .unique(&["name"], "'이름'이 같은 사유가 이미 있습니다.")
        .permit(OWN, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .done()
}

pub(crate) fn seed(tx: &mut Tx) -> Res<()> {
    tx.seed_once("crm.lost_reasons", make_usual)
}

fn make_usual(tx: &mut Tx) -> Res<()> {
    for (place, name) in (1i64..).zip(REASONS) {
        let vals = vals! { "name" => name, "sequence" => place.saturating_mul(10) };
        tx.create(MODEL, vals)?;
    }
    Ok(())
}

pub(crate) fn screens(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "실주 사유")
            .stage(SETUP)
            .groups(&[MANAGER])
            .columns(&["name", "sequence"])
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .new_button("새 사유")
            .empty("실주 사유가 없습니다."),
    );
    s.form(
        FormView::new(MODEL)
            .section(Section::new("main", "실주 사유").fields(&["name", "sequence"])),
    );
}
