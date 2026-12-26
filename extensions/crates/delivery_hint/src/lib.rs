//! The smallest module from outside: what a driver should know about a customer ("뒷문으로"), written once at the customer
//! and shown on each delivery. It adds to two modules of the platform and changes neither.

use app_base::partner;
use app_stock::transfer;
use mbase::Res;
use mkernel::*;
use mui::{Module, Screens, Section, no_screens};

pub const MODULE: Module = Module {
    models: register,
    screens,
    admin: no_screens,
};

pub fn register(b: &mut Builder) -> Res<()> {
    b.extend(partner::MODEL)
        .field("delivery_hint", text("배송 안내").tracked())
        .done()?;
    b.extend(transfer::MODEL)
        .field(
            "delivery_hint",
            related("배송 안내", "partner_id.delivery_hint"),
        )
        .done()
}

pub fn screens(s: &mut Screens) {
    s.change_form(partner::MODEL, |form| {
        form.change_section("main", |main| main.fields(&["delivery_hint"]))
    });
    s.change_form(transfer::MODEL, |form| {
        form.section(
            Section::new("delivery_hint", "배송 안내")
                .fields(&["delivery_hint"])
                .when(field("delivery_hint").ne("")),
        )
    });
}

/// For `--demo`: one customer of the invented company has something to say.
pub fn load_demo(tx: &mut Tx) -> Res<()> {
    let customer = app_base::demo::partner(tx, "DC01")?;
    tx.write(
        partner::MODEL,
        &[customer],
        vals! { "delivery_hint" => "뒷문으로 들어와 주십시오" },
    )
}
