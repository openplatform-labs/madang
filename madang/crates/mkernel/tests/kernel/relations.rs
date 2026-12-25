//! Commands on the records behind an x2many.

use crate::shop::{Shop, builder, dec, line, open, refused};
use mkernel::*;

#[test]
fn each_command_on_lines() {
    let mut shop = Shop::new().unwrap();
    let (tea, cup) = (shop.tea, shop.cup);
    let id = shop.order(&[(tea, 1), (tea, 2), (tea, 3)]).unwrap();
    let other = shop.order(&[(cup, 1)]).unwrap();
    shop.run(|tx| {
        let lines = tx.links("shop.order", id, "line_ids")?;
        let foreign = tx.links("shop.order", other, "line_ids")?[0];
        let commands = vec![
            Cmd::Delete(lines[0]),
            Cmd::Update(lines[1], vals! { "quantity" => 20 }),
            line(cup, 5),
            Cmd::Link(foreign),
            line(tea, 7),
            Cmd::Update(-1, vals! { "quantity" => 6 }),
            Cmd::Delete(-2),
        ];
        tx.write("shop.order", &[id], vals! { "line_ids" => commands })?;
        let mut quantities = Vec::new();
        for line in tx.links("shop.order", id, "line_ids")? {
            quantities.push(tx.dec("shop.line", line, "quantity")?);
        }
        assert_eq!(quantities, vec![dec(20), dec(3), dec(1), dec(6)]);
        assert!(!tx.exists("shop.line", lines[0])?);
        assert!(tx.links("shop.order", other, "line_ids")?.is_empty());
        // A line can't be without its order, so taking it off deletes it.
        tx.write("shop.order", &[id], vals! { "line_ids" => vec![lines[1]] })?;
        assert_eq!(tx.links("shop.order", id, "line_ids")?, vec![lines[1]]);
        assert!(!tx.exists("shop.line", foreign)?);
        tx.write(
            "shop.order",
            &[id],
            vals! { "line_ids" => vec![Cmd::Clear] },
        )?;
        assert_eq!(tx.dec("shop.order", id, "total")?, dec(0));
        Ok(())
    })
    .unwrap();
    let unknown = shop.run(|tx| {
        tx.write(
            "shop.order",
            &[id],
            vals! { "line_ids" => vec![Cmd::Update(-1, vals! {})] },
        )
    });
    assert!(refused(unknown).starts_with("not found:"));
    shop.db.audit().unwrap();
}

#[test]
fn each_command_on_links() {
    let mut shop = Shop::new().unwrap();
    let (kim, lee) = (shop.kim, shop.lee);
    shop.run(|tx| {
        let new = vec![
            Cmd::Create(vals! { "name" => "가" }),
            Cmd::Create(vals! { "name" => "나" }),
        ];
        tx.write("shop.partner", &[kim], vals! { "tag_ids" => new })?;
        let tags = tx.links("shop.partner", kim, "tag_ids")?;
        tx.write(
            "shop.partner",
            &[lee],
            vals! { "tag_ids" => vec![Cmd::Link(tags[0]), Cmd::Link(tags[0])] },
        )?;
        assert_eq!(tx.links("shop.tag", tags[0], "partner_ids")?.len(), 2);
        // Taking a tag off doesn't delete it.
        tx.write(
            "shop.partner",
            &[kim],
            vals! { "tag_ids" => vec![Cmd::Unlink(tags[0])] },
        )?;
        assert_eq!(tx.links("shop.tag", tags[0], "partner_ids")?, vec![lee]);
        // From the other side.
        let commands = vec![
            Cmd::Unlink(lee),
            Cmd::Link(kim),
            Cmd::Create(vals! { "name" => "새 손님" }),
        ];
        tx.write("shop.tag", &[tags[0]], vals! { "partner_ids" => commands })?;
        let partners = tx.links("shop.tag", tags[0], "partner_ids")?;
        assert!(partners.contains(&kim) && !partners.contains(&lee) && partners.len() == 2);
        tx.write(
            "shop.partner",
            &[kim],
            vals! { "tag_ids" => vec![Cmd::Delete(tags[1])] },
        )?;
        assert!(!tx.exists("shop.tag", tags[1])?);
        Ok(())
    })
    .unwrap();
    shop.db.audit().unwrap();
}

#[test]
fn reading_along_paths() {
    let mut shop = Shop::new().unwrap();
    let (tea, cup, kim) = (shop.tea, shop.cup, shop.kim);
    let id = shop.order(&[(tea, 1), (cup, 1), (tea, 1)]).unwrap();
    shop.run(|tx| {
        // Each product once, in the order in which it comes up.
        assert_eq!(
            tx.links("shop.order", id, "line_ids.product_id")?,
            vec![tea, cup]
        );
        assert_eq!(
            tx.links("shop.partner", kim, "order_ids.line_ids.order_id")?,
            vec![id]
        );
        // An empty link on the way gives an empty value of the right type.
        assert_eq!(tx.text("shop.order", id, "partner_id.parent_id.name")?, "");
        assert_eq!(
            tx.dec("shop.order", id, "partner_id.parent_id.limit")?,
            dec(0)
        );
        assert!(!tx.flag("shop.order", id, "partner_id.parent_id.active")?);
        assert!(refused(tx.text("shop.order", id, "total")).starts_with("bug:"));
        assert!(refused(tx.get("shop.order", id, "line_ids.quantity")).starts_with("bug:"));
        let rows = tx.read(
            "shop.order",
            &[id],
            &["name", "partner_id.name", "line_count"],
        )?;
        assert_eq!(rows, vec![vec!["S0001".into(), "김가네".into(), 3.into()]]);
        assert_eq!(tx.label("shop.partner", kim)?, "김가네");
        assert_eq!(tx.link_label("shop.order", id, "partner_id.parent_id")?, "");
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_member_is_a_partner_with_more() {
    let mut shop = Shop::new().unwrap();
    shop.run(|tx| {
        let above = tx.find("shop.partner", field("name").eq("김가네"))?;
        let member = vals! { "name" => "최", "card" => "7", "parent_id" => above, "tag_ids" => vec![Cmd::Create(vals! { "name" => "새" })] };
        let id = tx.create("shop.member", member)?;
        let partner = tx.link("shop.member", id, "partner_id")?.unwrap_or(0);
        assert_eq!(tx.text("shop.partner", partner, "full_name")?, "김가네 / 최");
        assert_eq!(tx.text("shop.member", id, "tag_text")?, "새");
        // The defaults of the partner apply.
        assert!(tx.flag("shop.member", id, "active")?);
        tx.write("shop.member", &[id], vals! { "name" => "정", "card" => "9" })?;
        assert_eq!(tx.text("shop.partner", partner, "name")?, "정");
        assert_eq!(tx.search("shop.member", field("name").eq("정"))?, vec![id]);
        // An archived partner takes its member out of sight.
        tx.set("shop.partner", partner, "active", false)?;
        assert!(tx.search("shop.member", Domain::All)?.is_empty());
        Ok(())
    })
    .unwrap();
}

pub fn with_sublines() -> Builder {
    let mut b = builder().unwrap();
    b.extend("shop.line")
        .field(
            "above_id",
            many2one("윗줄", "shop.line").on_delete_cascade(),
        )
        .done()
        .unwrap();
    b
}

#[test]
fn lines_that_go_with_other_lines() {
    let mut shop = open(with_sublines()).unwrap();
    let tea = shop.tea;
    // The second line goes with the first one, and the command for it comes too late.
    type Commands = fn(&[i64]) -> Vec<Cmd>;
    let ways: [(Commands, usize); 4] = [
        (|_| vec![Cmd::Clear], 0),
        (|lines| vec![Cmd::Set(vec![lines[2]])], 1),
        (
            |lines| vec![Cmd::Delete(lines[0]), Cmd::Delete(lines[1])],
            1,
        ),
        (
            |lines| vec![Cmd::Unlink(lines[0]), Cmd::Unlink(lines[1])],
            1,
        ),
    ];
    for (commands, left) in ways {
        let id = shop.order(&[(tea, 1), (tea, 2), (tea, 3)]).unwrap();
        shop.run(|tx| {
            let lines = tx.links("shop.order", id, "line_ids")?;
            tx.set("shop.line", lines[1], "above_id", lines[0])?;
            tx.set("shop.order", id, "line_ids", commands(&lines))?;
            assert_eq!(tx.links("shop.order", id, "line_ids")?.len(), left);
            // A line that was never there is still a mistake.
            let unknown =
                tx.attempt(|tx| tx.set("shop.order", id, "line_ids", vec![Cmd::Delete(lines[0])]));
            assert!(refused(unknown).starts_with("not found:"));
            Ok(())
        })
        .unwrap();
    }
    shop.db.audit().unwrap();
}
