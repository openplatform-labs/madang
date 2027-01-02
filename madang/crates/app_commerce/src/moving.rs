//! From the time when a shop was its own channel. The old fields stay, since what is in them can't be thrown away at a start,
//! but nobody sees them and nothing reads them after the move.

use crate::{cart, channel, member, order as ours, site};
use app_sale::order;
use mbase::Res;
use mkernel::*;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let old = |it: Field| it.groups(&[]).readonly().no_copy();
    b.extend(site::MODEL)
        .field("tells_stock", old(boolean("재고를 말로 보이기 (옛 자리)")))
        .field(
            "confirms_itself",
            old(boolean("주문을 저절로 확정 (옛 자리)")),
        )
        .done()?;
    for model in [channel::CATALOG, member::MODEL] {
        b.extend(model)
            .field("site_id", old(many2one("매장 (옛 자리)", site::MODEL)))
            .done()?;
    }
    Ok(())
}

pub(crate) fn seed(tx: &mut Tx) -> Res<()> {
    tx.seed_once("commerce.channels", |tx| {
        let old = field("channel_id").is_empty();
        for id in tx.page(site::MODEL, &Query::new(old).archived())? {
            give_channel(tx, id)?;
        }
        Ok(())
    })
}

fn give_channel(tx: &mut Tx, id: i64) -> Res<()> {
    let was_here = Query::new(field("site_id").eq(id)).archived();
    let catalogs = tx.page(channel::CATALOG, &was_here)?;
    let vals = vals! {
        "name" => tx.text(site::MODEL, id, "name")?,
        "company_id" => tx.link(site::MODEL, id, "company_id")?,
        "tells_stock" => tx.flag(site::MODEL, id, "tells_stock")?,
        "confirms_itself" => tx.flag(site::MODEL, id, "confirms_itself")?,
        "active" => tx.flag(site::MODEL, id, "active")?,
        "catalog_ids" => catalogs,
    };
    let own = tx.create(channel::MODEL, vals)?;
    tx.set(site::MODEL, id, "channel_id", own)?;
    site::name_them(tx, &[id])?;
    for member in tx.page(member::MODEL, &was_here)? {
        tx.set(member::MODEL, member, "channel_ids", vec![own])?;
        let carts = tx.search(cart::MODEL, field("member_id").eq(member))?;
        tx.write(cart::MODEL, &carts, vals! { "channel_id" => own })?;
        // Somebody who has been at another shop may have ordered there, and nothing says which order is of when.
        if !has_moved(tx, member)? {
            let sent = tx.search(order::MODEL, field(ours::MEMBER).eq(member))?;
            tx.write(order::MODEL, &sent, vals! { ours::CHANNEL => own })?;
        }
    }
    Ok(())
}

fn has_moved(tx: &mut Tx, member: i64) -> Res<bool> {
    let changed = field("log_id.model")
        .eq(member::MODEL)
        .and(field("log_id.res_id").eq(member))
        .and(field("field").eq("site_id"));
    Ok(tx.count("mail.log.change", changed)? > 0)
}
