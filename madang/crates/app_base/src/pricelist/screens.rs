use super::{MODEL, RULES, add_rule, report};
use crate::partner;
use crate::rail::PRICES;
use mkernel::field;
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "가격표")
            .stage(PRICES)
            .columns(&["name", "currency_id", "country_ids", "sequence"])
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .new_button("새 가격표"),
    );
    s.form(
        FormView::new(MODEL)
            .facts(&["currency_id", "country_ids"])
            .next("add_rule")
            .next("rules")
            .section(
                Section::new("main", "가격표")
                    .fields(&["name", "currency_id", "country_ids"])
                    .fields(&["sequence", "company_id"]),
            )
            .lines(
                Lines::new("rule_ids", "가격 규칙")
                    .column(LineField::new("target").wide())
                    .columns(&["summary"])
                    .column(LineField::new("min_quantity").hide_zero())
                    .columns(&["unit_id", "start", "end"])
                    .readonly()
                    .empty("규칙이 없습니다. 모든 상품을 판매가 그대로 팝니다."),
            ),
    );
    rules(s);
    add_rule::screens(s);
    report::screens(s);
    s.change_form(partner::MODEL, |form| {
        form.change_section("terms", |terms| terms.fields(&["pricelist_id"]))
    });
}

/// Which category or product a rule is for.
fn target(field_of_target: &str, scope: &str) -> Item {
    let is_it = field("scope").eq(scope);
    Item::new(field_of_target)
        .when(is_it.clone())
        .required_when(is_it)
}

/// A rule has too many fields for a line of a table.
fn rules(s: &mut Screens) {
    s.list(
        ListView::new(RULES, "가격 규칙")
            .stage(PRICES)
            .columns(&["pricelist_id", "target", "summary"])
            .column(Column::new("min_quantity").hide_zero())
            .column(Column::new("start").hide_narrow())
            .column(Column::new("end").hide_narrow())
            .group_by(&["pricelist_id", "scope", "method"])
            .new_button("새 가격 규칙")
            .empty("가격 규칙이 없습니다. 규칙이 없으면 판매가 그대로입니다."),
    );
    let is_adjusted = field("method").ne("fixed");
    let on_list = is_adjusted.clone().and(field("base").eq("pricelist"));
    s.form(
        FormView::new(RULES)
            .facts(&["pricelist_id", "summary"])
            .warning(
                Tone::Warn,
                "고정가가 0입니다. 이 규칙에 맞는 상품은 0원에 팔립니다.",
                field("method").eq("fixed").and(field("price").eq(0)),
            )
            .section(
                Section::new("main", "대상")
                    .fields(&["pricelist_id", "scope"])
                    .item(target("category_id", "category"))
                    .item(target("template_id", "template"))
                    .item(target("product_id", "product"))
                    .item(Item::new("min_quantity").hide_zero())
                    .item(Item::new("unit_id").placeholder("모든 단위"))
                    .fields(&["start", "end"]),
            )
            .section(
                Section::new("price", "가격")
                    .fields(&["method"])
                    .item(Item::new("price").when(field("method").eq("fixed")))
                    .item(Item::new("base").when(is_adjusted.clone()))
                    .item(
                        Item::new("base_pricelist_id")
                            .when(on_list.clone())
                            .required_when(on_list),
                    )
                    .item(Item::new("percent").when(is_adjusted.clone())),
            )
            .section(
                Section::new("fine", "끝자리와 한도")
                    .when(is_adjusted)
                    .item(Item::new("round").hide_zero())
                    .item(Item::new("surcharge").hide_zero())
                    .item(Item::new("min_margin").hide_zero())
                    .item(Item::new("max_margin").hide_zero()),
            ),
    );
}
