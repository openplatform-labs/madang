use super::{MODEL, TAGS};
use crate::rail::PARTNERS;
use mkernel::field;
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    list(s);
    form(s);
    s.list(
        ListView::new(TAGS, "거래처 태그")
            .stage(PARTNERS)
            .columns(&["name"])
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .new_button("새 태그"),
    );
    s.form(FormView::new(TAGS).section(Section::new("main", "태그").fields(&["name"])));
}

fn list(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "거래처")
            .stage(PARTNERS)
            .column(Column::new("label").label("거래처"))
            .columns(&["code", "business_number"])
            .column(Column::new("phone").hide_narrow())
            .column(Column::new("email").hide_narrow())
            .column(Column::new("tag_ids").hide_narrow())
            .facet(Facet::new("top", "회사와 개인", field("parent_id").is_empty()).group("level"))
            .facet(Facet::new("contact", "담당자", field("type").eq("contact")).group("level"))
            .facet(
                Facet::new(
                    "customer",
                    "고객",
                    field("commercial_id.is_customer").eq(true),
                )
                .group("role"),
            )
            .facet(
                Facet::new(
                    "vendor",
                    "공급처",
                    field("commercial_id.is_vendor").eq(true),
                )
                .group("role"),
            )
            .facet(Facet::new(
                "mine",
                "내 담당",
                field("user_id").eq(mkernel::me()),
            ))
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .selected(&["top"])
            .group_by(&["commercial_id", "user_id", "state_id", "country_id"])
            .new_button("새 거래처")
            .empty("거래처가 없습니다. 첫 거래처를 만드십시오."),
    );
}

fn form(s: &mut Screens) {
    let is_top = field("parent_id").is_empty();
    let is_company = field("type").eq("company");
    let needs_name = field("type").is_in(["company", "person", "contact"]);
    s.form(
        FormView::new(MODEL)
            .kind("type")
            .facts(&["code", "business_number"])
            .warning(
                Tone::Warn,
                "사업자등록번호가 같은 거래처가 이미 있습니다. 보관한 거래처도 확인해 주십시오.",
                field("has_same_number").eq(true),
            )
            .section(
                Section::new("main", "기본 정보")
                    .item(
                        Item::new("name")
                            .placeholder("상호나 이름")
                            .required_when(needs_name),
                    )
                    .fields(&["type", "parent_id"])
                    .item(Item::new("position").when(field("type").eq("contact")))
                    .fields(&["code", "is_customer", "is_vendor", "user_id", "tag_ids"]),
            )
            .section(
                Section::new("contact", "연락처")
                    .item(Item::new("phone").input(InputKind::Tel))
                    .item(Item::new("mobile").input(InputKind::Tel))
                    .item(Item::new("email").input(InputKind::Email))
                    .item(Item::new("website")),
            )
            .section(
                Section::new("address", "주소")
                    .fields(&["zip", "country_id", "state_id", "city"])
                    .item(Item::new("street").wide())
                    .item(Item::new("street2").wide()),
            )
            .section(
                Section::new("business", "사업자 정보")
                    .when(is_top.clone())
                    .item(Item::new("business_number").placeholder("000-00-00000"))
                    .item(Item::new("representative").when(is_company.clone()))
                    .item(Item::new("business_type").when(is_company.clone()))
                    .item(Item::new("business_item").when(is_company)),
            )
            .section(Section::new("terms", "거래 조건").when(is_top.clone()))
            .lines(
                Lines::new("child_ids", "담당자와 주소")
                    .column(LineField::new("name").wide())
                    .columns(&["type", "position", "phone"])
                    .column(LineField::new("email").wide())
                    .empty("담당자나 배송지가 없습니다."),
            )
            .section(
                Section::new("more", "그 밖")
                    .item(Item::new("note").wide())
                    .item(Item::new("company_id").when(is_top)),
            ),
    );
}
