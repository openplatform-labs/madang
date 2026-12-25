//! The invented company, as somebody finds it on the first day.

use crate::setup::*;
use app_purchase::demo;
use app_stock::check;
use mbase::Res;
use mkernel::*;

#[test]
fn it_has_something_of_everything() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), demo::load)?;
    db.run(&Ctx::system(), check::invariants)?;
    db.audit()?;
    db.run(&Ctx::system(), |tx| {
        for (name, value) in [
            ("state", "draft"),
            ("state", "sent"),
            ("state", "to_approve"),
            ("state", "confirmed"),
            ("receipt_state", "pending"),
            ("receipt_state", "partial"),
            ("receipt_state", "full"),
            ("invoice_state", "to_bill"),
            ("invoice_state", "billed"),
        ] {
            let count = tx.count(ORDER, field(name).eq(value))?;
            assert!(count > 0, "no order with {name} {value}");
        }
        // The bills whose price or rate isn't that of the order.
        let gaps = field("line_ids").any(field("gap_line_id").is_set());
        assert_eq!(tx.count(MOVE, gaps)?, 3);
        // The manager reads who asks for the approval.
        let asked = field("model")
            .eq(ORDER)
            .and(field("kind").eq("note"))
            .and(field("user_id.login").eq("purchase"));
        assert_eq!(tx.count("mail.log", asked)?, 1);
        // Loading it again adds nothing.
        let before = tx.count(ORDER, Domain::All)?;
        demo::load(tx)?;
        assert_eq!(tx.count(ORDER, Domain::All)?, before);
        Ok(())
    })
}
