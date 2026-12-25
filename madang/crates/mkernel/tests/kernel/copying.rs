use crate::shop::{Shop, day, dec};
use mbase::{Clock, DateTime, Res};
use mkernel::*;

#[test]
fn a_copy_starts_anew_where_it_should() {
    let mut shop = Shop::new().unwrap();
    let (tea, cup, lee) = (shop.tea, shop.cup, shop.lee);
    let id = shop.order(&[(tea, 2), (cup, 1)]).unwrap();
    shop.run(|tx| {
        let line = tx.links("shop.order", id, "line_ids")?[0];
        tx.set("shop.line", line, "price", 1000)?;
        tx.write(
            "shop.order",
            &[id],
            vals! { "state" => "open", "note" => "급함", "date" => day("2020-02-02") },
        )?;
        let copy = tx.copy("shop.order", id, vals! { "partner_id" => lee })?;
        assert_eq!(tx.text("shop.order", copy, "name")?, "S0002");
        assert_eq!(tx.text("shop.order", copy, "state")?, "draft");
        assert_eq!(tx.text("shop.order", copy, "note")?, "급함");
        assert_eq!(tx.text("shop.order", copy, "partner_name")?, "이가네");
        // The price that was typed is copied, and the total is computed from it.
        assert_eq!(tx.dec("shop.order", copy, "total")?, dec(14_000));
        let lines = tx.links("shop.order", copy, "line_ids")?;
        assert_eq!(lines.len(), 2);
        assert!(!lines.contains(&line));
        assert_eq!(tx.links("shop.order", id, "line_ids")?.len(), 2);
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_copy_of_an_extension_extends_a_copy() {
    let mut shop = Shop::new().unwrap();
    shop.run(|tx| {
        let tags = vec![Cmd::Create(vals! { "name" => "표" })];
        let id = tx.create(
            "shop.member",
            vals! { "name" => "최", "card" => "7", "tag_ids" => tags },
        )?;
        let copy = tx.copy("shop.member", id, vals! { "card" => "8" })?;
        assert_ne!(
            tx.link("shop.member", id, "partner_id")?,
            tx.link("shop.member", copy, "partner_id")?
        );
        assert_eq!(tx.text("shop.member", copy, "name")?, "최");
        // The tag itself is shared.
        assert_eq!(
            tx.links("shop.member", id, "tag_ids")?,
            tx.links("shop.member", copy, "tag_ids")?
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn only_the_same_work_keeps_its_ties() -> Res<()> {
    let mut b = Builder::new();
    b.model("ship.parcel", "소포")
        .field("name", text("이름"))
        .field("order", text("주문").carried())
        .field("rest_of", many2one("먼저 보낸 것", "ship.parcel").no_copy())
        .field(
            "part_ids",
            one2many("품목", "ship.part", "parcel_id").copy(),
        )
        .done()?;
    b.model("ship.part", "품목")
        .field("parcel_id", many2one("소포", "ship.parcel"))
        .field("order_line", integer("주문 줄").carried())
        .done()?;
    let clock = Clock::fixed(DateTime::from_secs(1_798_070_400)?);
    let mut db = Db::in_memory(b.build()?, clock)?;
    db.run(&Ctx::system(), |tx| {
        let part = Cmd::Create(vals! { "order_line" => 7 });
        let vals = vals! { "name" => "책", "order" => "S1", "part_ids" => vec![part] };
        let first = tx.create("ship.parcel", vals)?;
        let rest = tx.carry_on("ship.parcel", first, vals! { "rest_of" => first })?;
        let twin = tx.copy("ship.parcel", rest, vals! {})?;
        for (id, order, line) in [(rest, "S1", 7), (twin, "", 0)] {
            assert_eq!(tx.text("ship.parcel", id, "name")?, "책");
            assert_eq!(tx.text("ship.parcel", id, "order")?, order);
            let part = tx.links("ship.parcel", id, "part_ids")?[0];
            assert_eq!(tx.int("ship.part", part, "order_line")?, line);
        }
        assert_eq!(tx.link("ship.parcel", twin, "rest_of")?, None);
        Ok(())
    })
}

/// A copy that is like the original in what must be its own is always refused, so nobody should be offered it.
#[test]
fn only_what_may_exist_twice_can_be_copied() -> Res<()> {
    let mut b = Builder::new();
    b.model("a.free", "자유")
        .field("name", text("이름").required())
        .field("code", text("코드"))
        .unique(&["code"], "이미 있는 코드입니다.")
        .done()?;
    b.model("a.named", "이름")
        .field("name", text("이름").required())
        .unique(&["name"], "이미 있는 이름입니다.")
        .done()?;
    b.model("a.coded", "코드")
        .field("code", text("코드").required().no_copy())
        .done()?;
    b.model("a.counted", "번호")
        .field("code", text("코드").required().no_copy().default("1"))
        .done()?;
    b.model("a.pair", "짝")
        .field("free_id", many2one("자유", "a.free").required())
        .field("day", date("날짜").no_copy())
        .field("other_id", many2one("다른", "a.free"))
        .unique(&["free_id", "day"], "그 날의 것이 이미 있습니다.")
        .done()?;
    b.model("a.rule", "규칙")
        .field("free_id", many2one("자유", "a.free"))
        .unique(&["free_id"], "규칙은 하나입니다.")
        .done()?;
    let registry = b.build()?;
    let can = |model: &str| registry.can_copy(model);
    assert!(can("a.free")?);
    assert!(!can("a.named")?);
    assert!(!can("a.coded")?);
    assert!(can("a.counted")?);
    assert!(can("a.pair")?);
    assert!(!can("a.rule")?);
    Ok(())
}
