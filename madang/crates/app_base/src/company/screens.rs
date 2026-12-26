use super::MODEL;
use crate::SYSTEM;
use crate::rail::COMPANY;
use mkernel::field;
use mui::*;

/// The office only prints whose paper it is.
pub(crate) fn screens(s: &mut Screens) {
    s.letterhead(super::letterhead);
}

pub(crate) fn admin(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "회사")
            .stage(COMPANY)
            .groups(&[SYSTEM])
            .columns(&["name", "business_number", "currency_id", "phone"])
            .new_button("새 회사"),
    );
    s.letterhead(super::letterhead);
    let is_known = field("partner_id").is_set();
    s.form(
        FormView::new(MODEL)
            .section(Section::new("main", "회사").fields(&["name", "currency_id", "zone"]))
            .section(
                Section::new("later", "주소와 사업자 정보")
                    .note("저장하면 적을 수 있습니다.")
                    .when(field("partner_id").is_empty()),
            )
            .section(
                Section::new("business", "사업자 정보")
                    .when(is_known.clone())
                    .fields(&["business_number", "representative"])
                    .fields(&["business_type", "business_item"]),
            )
            .section(
                Section::new("address", "주소와 연락처")
                    .when(is_known)
                    .fields(&["zip", "country_id", "state_id", "city"])
                    .item(Item::new("street").wide())
                    .item(Item::new("street2").wide())
                    .item(Item::new("phone").input(InputKind::Tel))
                    .item(Item::new("email").input(InputKind::Email))
                    .item(Item::new("website")),
            )
            // The modules put their fields for the company in here.
            .section(Section::new("rules", "업무 기준"))
            .no_delete(),
    );
}
