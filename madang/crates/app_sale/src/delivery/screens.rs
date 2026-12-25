//! Where a transfer comes from and what the order says about the goods, on its form.

use super::{ORDER, WORDING};
use app_stock::transfer;
use mkernel::field;
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    s.change_form(transfer::MODEL, |form| {
        form.flow_of("sale_id.lead_id")
            .flow_of(ORDER)
            .change_section("main", |section| {
                section.item(Item::new(WORDING).wide().when(field(WORDING).is_set()))
            })
    });
}
