use super::{ATTRIBUTE, CATEGORY, MODEL, OPTION, TEMPLATE, VALUE};
use crate::rail::PRODUCTS;
use mkernel::field;
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    products(s);
    templates(s);
    details(s);
}

fn products(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "상품")
            .stage(PRODUCTS)
            .columns(&["full_name", "code", "category_id"])
            .column(Column::new("price").label("판매가"))
            .column(Column::new("cost").hide_zero().hide_narrow())
            .columns(&["unit_id"])
            .column(Column::new("barcode").hide_narrow())
            .facet(Facet::new("sold", "판매 가능", field("can_sell").eq(true)))
            .facet(Facet::new("bought", "구매 가능", field("can_buy").eq(true)))
            .facet_each("type")
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .group_by(&["category_id", "type", "template_id"])
            .board(
                BoardView::by("category_id")
                    .note(&["price", "unit_id"])
                    .moves(Moves::Write),
            )
            .chart(ChartView::bar("category_id"))
            .new_button("새 상품")
            .empty("상품이 없습니다. 첫 상품을 만드십시오."),
    );
    let has_options = field("option_text").is_set();
    s.form(
        FormView::new(MODEL)
            .facts(&["category_id", "unit_id"])
            .fact_when("template_id", has_options.clone())
            .warning(
                Tone::Warn,
                "상품 코드가 같은 상품이 이미 있습니다.",
                field("has_same_code").eq(true),
            )
            .section(
                Section::new("main", "상품")
                    .item(Item::new("name").wide())
                    .item(Item::new("option_text").when(has_options.clone()))
                    .fields(&["type", "is_stocked", "category_id", "unit_id"])
                    .fields(&["code", "barcode", "can_sell", "can_buy"]),
            )
            .section(
                Section::new("price", "가격")
                    .fields(&["list_price"])
                    .item(Item::new("price_extra").when(has_options.clone()))
                    .item(Item::new("price").when(has_options))
                    .fields(&["cost"]),
            )
            .section(
                Section::new("more", "그 밖")
                    .item(Item::new("weight").hide_zero())
                    .item(Item::new("volume").hide_zero())
                    .item(Item::new("sale_text").wide())
                    .item(Item::new("note").wide())
                    .fields(&["company_id"]),
            ),
    );
}

fn templates(s: &mut Screens) {
    s.list(
        ListView::new(TEMPLATE, "옵션과 공통 정보")
            .stage(PRODUCTS)
            .columns(&["name", "category_id", "list_price", "unit_id"])
            .columns(&["variant_count"])
            .facet(Facet::new(
                "options",
                "옵션 있음",
                field("option_ids").is_set(),
            ))
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .group_by(&["category_id", "type"])
            .new_button("옵션이 있는 새 상품"),
    );
    s.form(
        FormView::new(TEMPLATE)
            .facts(&["category_id", "list_price", "variant_count"])
            .section(
                Section::new("main", "공통 정보")
                    .item(Item::new("name").wide())
                    .fields(&["type", "is_stocked", "category_id", "unit_id"])
                    .fields(&["can_sell", "can_buy", "list_price"]),
            )
            .lines(
                Lines::new("option_ids", "옵션")
                    .column(LineField::new("value_id").wide())
                    .column(LineField::new("extra").hide_zero())
                    .columns(&["active"])
                    .empty("색이나 크기가 여럿이면 옵션을 더하십시오. 조합마다 상품이 생깁니다."),
            )
            .lines(
                Lines::new("exclusion_ids", "만들지 않는 조합")
                    .when(field("option_ids").is_set())
                    .columns(&["first_id", "second_id"])
                    .empty("모든 조합을 만듭니다."),
            )
            .lines(
                Lines::new("variant_ids", "상품")
                    .column(LineField::new("label").label("상품").wide())
                    .columns(&["barcode", "price", "cost", "active"])
                    .readonly()
                    .empty("저장하면 조합마다 상품이 생깁니다."),
            )
            .section(
                Section::new("more", "그 밖")
                    .item(Item::new("sale_text").wide())
                    .item(Item::new("note").wide())
                    .fields(&["company_id"]),
            ),
    );
    s.form(
        FormView::new(OPTION).section(Section::new("main", "옵션").fields(&[
            "template_id",
            "value_id",
            "extra",
            "active",
        ])),
    );
}

fn details(s: &mut Screens) {
    s.list(
        ListView::new(CATEGORY, "상품 분류")
            .stage(PRODUCTS)
            .column(Column::new("full_name").label("분류"))
            .new_button("새 분류"),
    );
    s.form(
        FormView::new(CATEGORY)
            .section(Section::new("main", "분류").fields(&["name", "parent_id"]))
            .lines(
                Lines::new("child_ids", "하위 분류")
                    .columns(&["name"])
                    .empty("하위 분류가 없습니다."),
            ),
    );
    s.list(
        ListView::new(ATTRIBUTE, "상품 속성")
            .stage(PRODUCTS)
            .columns(&["name", "makes_variants", "choices"])
            .new_button("새 속성"),
    );
    s.form(
        FormView::new(ATTRIBUTE)
            .section(
                Section::new("main", "속성")
                    .fields(&["name", "makes_variants"])
                    .item(Item::new("sequence").hide_zero()),
            )
            .lines(
                Lines::new("value_ids", "값")
                    .columns(&["name"])
                    .column(LineField::new("extra").hide_zero())
                    .sequence("sequence")
                    .empty("빨강, 파랑처럼 고를 수 있는 값을 더하십시오."),
            ),
    );
    s.form(
        FormView::new(VALUE).section(Section::new("main", "속성 값").fields(&[
            "attribute_id",
            "name",
            "extra",
            "sequence",
        ])),
    );
}
