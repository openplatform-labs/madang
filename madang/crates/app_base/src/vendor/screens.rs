use super::MODEL;
use crate::product;
use crate::rail::PRICES;
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "공급처 가격")
            .stage(PRICES)
            .columns(&["partner_id"])
            .columns(&["template_id"])
            .column(Column::new("min_quantity").hide_zero())
            .columns(&["unit_id", "price", "currency_id"])
            .column(Column::new("discount").hide_zero())
            .column(Column::new("delay_days").hide_zero().hide_narrow())
            .column(Column::new("end").hide_narrow())
            .group_by(&["partner_id", "template_id"])
            .new_button("새 공급처 가격"),
    );
    s.form(
        FormView::new(MODEL)
            .facts(&["template_id", "product_id"])
            .section(
                Section::new("main", "공급처와 상품")
                    .fields(&["partner_id", "template_id"])
                    .item(Item::new("product_id").placeholder("모든 옵션"))
                    .fields(&["vendor_code", "vendor_name"])
                    .item(Item::new("sequence").hide_zero())
                    .fields(&["company_id"]),
            )
            .section(
                Section::new("price", "가격")
                    .fields(&["price", "currency_id", "unit_id"])
                    .item(Item::new("min_quantity").hide_zero())
                    .item(Item::new("discount").hide_zero())
                    .item(Item::new("delay_days").hide_zero())
                    .fields(&["start", "end"]),
            ),
    );
    s.change_form(product::TEMPLATE, |form| {
        form.after("variant_ids").lines(of_product())
    });
    s.change_form(product::MODEL, |form| {
        form.after("price").lines(of_product())
    });
}

fn of_product() -> Lines {
    Lines::new("vendor_price_ids", "공급처 가격")
        .column(LineField::new("partner_id").wide())
        .column(LineField::new("min_quantity").hide_zero())
        .columns(&["unit_id", "price", "currency_id"])
        .column(LineField::new("discount").hide_zero())
        .column(LineField::new("delay_days").hide_zero())
        .empty("공급처 가격이 없습니다. 발주하려면 적어 두십시오.")
}
