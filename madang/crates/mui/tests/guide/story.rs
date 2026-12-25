use crate::{RENTAL, REPAIR};
use mbase::Res;
use mkernel::*;
use mui::testing::{Browser, open, user};

#[test]
fn a_clerk_sees_what_waits() -> Res<()> {
    let app = open(&[RENTAL, REPAIR])?;
    let clerk = user(&app, "clerk", &["rental.clerk"])?;
    app.run(&Ctx::system(), |tx| {
        let drill = tx.create("rental.item", vals! { "name" => "드릴", "price" => 5000 })?;
        let line = Cmd::Create(vals! { "item_id" => drill, "days" => 2 });
        let loan = vals! { "customer" => "김가네", "line_ids" => vec![line] };
        let loan = tx.create("rental.loan", loan)?;
        tx.run_action("rental.loan", "hand_out", &[loan], &vals! {})
    })?;

    let browser = Browser::of(&app, clerk)?;
    assert_eq!(
        browser.data("shell", "/rail/1/label").as_str(),
        Some("대여")
    );
    assert_eq!(browser.data("shell", "/rail/1/count").as_int(), Some(1));
    browser.save(env!("CARGO_TARGET_TMPDIR"), "rental")
}
