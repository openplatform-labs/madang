//! The questions that screens ask about the declarations.

use crate::shop;
use mbase::Res;
use mkernel::*;

#[test]
fn a_condition_is_checked_without_running_it() -> Res<()> {
    let reg = shop::builder()?.build()?;
    let check = |condition: Domain| reg.check_condition("shop.order", &condition).is_ok();
    assert!(check(
        field("state")
            .eq("draft")
            .and(field("partner_id.email").is_set())
    ));
    assert!(!check(field("stat").eq("draft")));
    assert!(!check(field("state").eq("gone")));
    assert!(!check(field("partner_id").eq(this("partner_id"))));
    assert!(reg.check_condition("shop.nothing", &Domain::All).is_err());
    Ok(())
}

#[test]
fn an_order_is_checked_too() -> Res<()> {
    let reg = shop::builder()?.build()?;
    assert!(
        reg.check_order("shop.order", "partner_id.name desc, id")
            .is_ok()
    );
    assert!(reg.check_order("shop.order", "line_ids").is_err());
    assert!(reg.check_order("shop.order", "date down").is_err());
    Ok(())
}

#[test]
fn an_amount_knows_the_way_to_its_currency() -> Res<()> {
    let mut b = shop::builder()?;
    b.model("way.delivery", "배송")
        .field("order_id", many2one("주문", "shop.order").required())
        .field("order_total", related("주문 금액", "order_id.total"))
        .done()?;
    let reg = b.build()?;
    let path = |model: &str, path: &str| reg.currency_path(model, path).unwrap();
    assert_eq!(path("shop.order", "total").unwrap(), "currency_id");
    let line = path("shop.line", "order_id.total").unwrap();
    assert_eq!(line, "order_id.currency_id");
    // The currency of a related amount is next to the original.
    let total = path("way.delivery", "order_total").unwrap();
    assert_eq!(total, "order_id.currency_id");
    assert_eq!(path("shop.order", "quantity"), None);
    assert!(reg.currency_path("shop.order", "nothing").is_err());
    Ok(())
}

#[test]
fn names_that_a_screen_needs() -> Res<()> {
    let reg = shop::builder()?.build()?;
    assert!(reg.has_group("shop.clerk") && !reg.has_group("shop.boss"));
    assert_eq!(reg.currency_model("shop.order", "total")?, "shop.currency");
    assert!(reg.currency_model("shop.order", "quantity").is_err());
    assert_eq!(reg.model("shop.partner")?.search_by(), ["name", "email"]);
    assert_eq!(reg.model("shop.order")?.order(), "date desc, id desc");
    Ok(())
}
