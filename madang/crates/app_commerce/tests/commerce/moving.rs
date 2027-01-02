//! Shops from before there were channels become one each at the first start, and once.

use crate::setup::*;
use app_base::{partner, product};
use app_commerce::{channel, desk, mark, member, order as ours, site};
use app_sale::order;
use mbase::{Clock, Json, Res};
use mkernel::*;

const CARTS: &str = "commerce.cart";

/// What the move has to do with, as it was declared when a shop was its own channel.
fn before(b: &mut Builder) -> Res<()> {
    let of_site = || related("파는 회사", "site_id.company_id").stored();
    b.model(site::MODEL, "매장")
        .field("name", text("이름").required())
        .field(
            "company_id",
            many2one("회사", "res.company")
                .required()
                .default(my_company()),
        )
        .field("tells_stock", boolean("재고").default(true))
        .field("confirms_itself", boolean("저절로"))
        .field("active", boolean("사용").default(true))
        .done()?;
    b.model(channel::CATALOG, "상품 묶음")
        .field("name", text("이름").required())
        .field("site_id", many2one("매장", site::MODEL).required())
        .field("company_id", of_site())
        .field("category_ids", many2many("상품 분류", product::CATEGORY))
        .field("partner_ids", many2many("이 고객에게만", partner::MODEL))
        .field("is_closed", boolean("정한 고객에게만"))
        .field("active", boolean("사용").default(true))
        .done()?;
    b.model(member::MODEL, "고객 계정")
        .field("partner_id", many2one("사람", partner::MODEL).required())
        .field(
            "customer_id",
            related("고객사", "partner_id.commercial_id").stored(),
        )
        .field(
            "site_id",
            many2one("매장", site::MODEL).required().tracked(),
        )
        .field("company_id", of_site())
        .field("email", text("이메일").required())
        .field("active", boolean("사용").default(true))
        .field("user_id", many2one("계정", "res.users"))
        .field("password", text("비밀번호"))
        .logged()
        .done()?;
    b.model(CARTS, "장바구니")
        .field("member_id", many2one("담은 사람", member::MODEL).required())
        .field("customer_id", many2one("고객사", partner::MODEL).required())
        .done()?;
    b.extend(order::MODEL)
        .field(ours::MEMBER, many2one("주문한 고객", member::MODEL))
        .done()
}

struct Old {
    /// In use, and not.
    sites: [i64; 2],
    /// Who has always been at the first shop, and who came from the second.
    members: [i64; 2],
    orders: [i64; 2],
    /// What one of us has written.
    own: i64,
    company: i64,
}

fn fill(tx: &mut Tx) -> Res<Old> {
    let company = tx.create("res.company", vals! { "name" => "둘째 회사" })?;
    let category = tx.create(product::CATEGORY, vals! { "name" => "공구" })?;
    let vals = vals! { "name" => "렌치", "list_price" => 70, "category_id" => category };
    tx.create(product::MODEL, vals)?;
    let mut sites = [0; 2];
    for (place, active) in sites.iter_mut().zip([true, false]) {
        let vals = vals! {
            "name" => format!("매장 {active}"), "company_id" => company, "active" => active,
            "tells_stock" => !active, "confirms_itself" => active,
        };
        *place = tx.create(site::MODEL, vals)?;
        for active in [true, false] {
            let vals = vals! {
                "name" => format!("묶음 {active}"), "site_id" => *place, "active" => active,
                "category_ids" => vec![category],
            };
            tx.create(channel::CATALOG, vals)?;
        }
    }
    let vals = vals! { "name" => "갑회사", "type" => "company" };
    let customer = tx.create(partner::MODEL, vals)?;
    let (mut members, mut orders) = ([0; 2], [0; 2]);
    for (no, name) in ["stays", "moves"].into_iter().enumerate() {
        let vals = vals! { "name" => name, "type" => "contact", "parent_id" => customer };
        let person = tx.create(partner::MODEL, vals)?;
        let vals = vals! { "name" => name, "login" => name, "is_outsider" => true };
        let user = tx.create("res.users", vals)?;
        let vals = vals! {
            "partner_id" => person, "site_id" => sites[no], "user_id" => user, "password" => "hash",
            "email" => format!("{name}@example.com"),
        };
        members[no] = tx.create(member::MODEL, vals)?;
        let vals = vals! {
            "partner_id" => person, ours::MEMBER => members[no], "user_id" => Value::Null,
        };
        orders[no] = tx.in_company(Some(company), |tx| tx.create(order::MODEL, vals))?;
        let vals = vals! { "member_id" => members[no], "customer_id" => customer };
        tx.create(CARTS, vals)?;
    }
    let vals = vals! { "partner_id" => customer, "user_id" => Value::Null };
    let own = tx.in_company(Some(company), |tx| tx.create(order::MODEL, vals))?;
    Ok(Old {
        sites,
        members,
        orders,
        own,
        company,
    })
}

#[test]
fn each_old_shop_becomes_one_channel() -> Res<()> {
    let folder = std::env::temp_dir().join(format!("madang-moving-{}", std::process::id()));
    let mut builder = Builder::new();
    for module in &MODULES[..5] {
        (module.models)(&mut builder)?;
    }
    before(&mut builder)?;
    let mut db = Db::open(&folder, builder.build()?, Clock::system())?;
    let old = db.run(&Ctx::system(), fill)?;
    db.run(&Ctx::system(), |tx| {
        tx.set(member::MODEL, old.members[1], "site_id", old.sites[0])
    })?;
    drop(db);
    for _ in 0..2 {
        let mut db = Db::open(&folder, registry()?, Clock::system())?;
        let (ctx, own) = db.run(&Ctx::system(), |tx| {
            let all = Query::new(Domain::All).archived();
            assert_eq!(tx.page(channel::MODEL, &all)?.len(), 2);
            let mut codes = Vec::new();
            for (site, active) in old.sites.into_iter().zip([true, false]) {
                let own = tx.link(site::MODEL, site, "channel_id")?.unwrap();
                assert_eq!(tx.link(site::MODEL, site, "company_id")?, Some(old.company));
                assert_eq!(
                    tx.link(channel::MODEL, own, "company_id")?,
                    Some(old.company)
                );
                assert_eq!(
                    tx.text(channel::MODEL, own, "name")?,
                    format!("매장 {active}")
                );
                assert_eq!(tx.flag(channel::MODEL, own, "active")?, active);
                assert_eq!(tx.flag(channel::MODEL, own, "confirms_itself")?, active);
                assert_eq!(tx.flag(channel::MODEL, own, "tells_stock")?, !active);
                let code = tx.text(site::MODEL, site, "code")?;
                assert_eq!(site::opens(tx, &code)?, active.then_some(own));
                codes.push(code);
            }
            assert_ne!(codes[0], codes[1]);
            let own = tx.link(site::MODEL, old.sites[0], "channel_id")?.unwrap();
            for id in old.members {
                assert_eq!(tx.links(member::MODEL, id, "channel_ids")?, [own]);
                let carts = field("member_id").eq(id).and(field("channel_id").eq(own));
                assert_eq!(tx.count(CARTS, carts)?, 1);
            }
            let [stays, moves] = old.orders;
            for (id, channel) in [(stays, Some(own)), (moves, None), (old.own, None)] {
                assert_eq!(tx.link(order::MODEL, id, ours::CHANNEL)?, channel);
            }
            let (ctx, _) = member::entrance(tx, old.members[0], own)?.unwrap();
            Ok((ctx, own))
        })?;
        // The catalogs went along, and what they have ordered is all there.
        let body = Json::parse("{}")?;
        for (path, count) in [("products", 1), ("orders", 2)] {
            let told = db.run(&ctx, |tx| desk::answer(tx, own, path, &body))?;
            assert_eq!(told.arr("rows")?.len(), count, "{path}");
        }
        let marks = db.run(&Ctx::system(), |tx| tx.count(mark::MODEL, Domain::All))?;
        assert_eq!(marks, 3);
        db.audit()?;
    }
    let _ = std::fs::remove_dir_all(&folder);
    Ok(())
}
