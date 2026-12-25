//! The taxes of products.

use crate::{MANAGER, tax};
use app_base::{USER, product};
use mbase::Res;
use mkernel::*;
use mui::*;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let taxes = |label: &str, kind: &str| {
        many2many(label, tax::MODEL)
            .limit_to(tax::usable(kind, "company_id"))
            .help("비워 두면 회계 설정의 세금을 씁니다.")
            .copy()
    };
    b.extend(product::TEMPLATE)
        .field("sale_tax_ids", taxes("매출 세금", "sale"))
        .field("purchase_tax_ids", taxes("매입 세금", "purchase"))
        .permit(MANAGER, "ru", Domain::All)
        .done()?;
    b.extend(product::MODEL)
        .permit(MANAGER, "ru", Domain::All)
        .done()
}

pub(crate) fn screens(s: &mut Screens) {
    for model in [product::MODEL, product::TEMPLATE] {
        s.change_form(model, |form| {
            form.after("main").section(
                Section::new("taxes", "세금")
                    .groups(&[USER])
                    .fields(&["sale_tax_ids", "purchase_tax_ids"]),
            )
        });
    }
}
