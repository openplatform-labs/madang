//! Where an invoice comes from, on its form, and the account for down payments in the settings of the books.

use super::entries::ACCOUNT;
use app_account::{entry, settings};
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    s.change_form(entry::MODEL, |form| {
        form.flow_of("sale_order_id.lead_id")
            .flow_of("sale_order_id")
    });
    s.change_form(settings::MODEL, |form| {
        form.change_section("accounts", |section| section.fields(&[ACCOUNT]))
    });
}
