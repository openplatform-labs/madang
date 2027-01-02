use crate::setup::*;
use app_base::{partner, user};
use app_commerce::{channel, member};
use mbase::Res;
use mkernel::*;

#[test]
fn the_doors_are_apart() -> Res<()> {
    for mut shop in Shop::each()? {
        let (gap, seller) = (shop.gap.clone(), shop.seller);
        let account = shop
            .work(|tx| tx.link(member::MODEL, gap.member, "user_id"))?
            .unwrap();
        for ctx in [
            Ctx::user(account),
            Ctx::admin(account),
            Ctx::at(Channel::Customer, seller),
        ] {
            assert!(shop.db.run(&ctx, |_| Ok(())).is_err(), "{ctx:?}");
        }
        shop.work(|tx| {
            // Nobody chooses a customer where people of ours are chosen.
            let it = field("id").eq(account);
            assert_eq!(tx.count(user::MODEL, user::people().and(it.clone()))?, 0);
            assert_eq!(tx.count(user::MODEL, app_crm::sellers().and(it))?, 0);
            let admins = group(tx, "base.system")?;
            let vals = vals! { "name" => "관리", "login" => "boss", "group_ids" => vec![admins] };
            tx.create(user::MODEL, vals)?;
            Ok(())
        })?;
        // Not even the administrator gives it a right or a password.
        let boss = shop
            .work(|tx| tx.find(user::MODEL, field("login").eq("boss")))?
            .unwrap();
        let found = shop.db.run(&Ctx::admin(boss), |tx| {
            tx.count(user::MODEL, field("id").eq(account))
        })?;
        assert_eq!(found, 0);
        let change = vals! { "is_outsider" => false };
        assert!(
            shop.db
                .run(&Ctx::admin(boss), |tx| tx.write(
                    user::MODEL,
                    &[account],
                    change
                ))
                .is_err()
        );
        assert!(
            shop.db
                .run(&Ctx::admin(boss), |tx| tx.set(
                    user::MODEL,
                    seller,
                    "is_outsider",
                    true
                ))
                .is_err()
        );
        shop.end()?;
    }
    Ok(())
}

#[test]
fn whoever_is_out_is_out_at_once() -> Res<()> {
    for which in 0..5 {
        let mut shop = Shop::new()?;
        let (gap, place) = (shop.gap.clone(), shop.channel);
        assert!(shop.ask(&gap, "products", "{}").is_ok());
        shop.work(|tx| match which {
            0 => tx.set(member::MODEL, gap.member, "active", false),
            1 => tx.set(partner::MODEL, gap.customer, "active", false),
            2 => tx.set(channel::MODEL, place, "active", false),
            3 => tx.set(partner::MODEL, gap.person, "active", false),
            _ => member::invite(tx, gap.member).map(|_| ()),
        })?;
        assert!(
            shop.work(|tx| member::entrance(tx, gap.member, place))?
                .is_none(),
            "{which}"
        );
        if which < 4 {
            assert!(shop.ask(&gap, "products", "{}").is_err(), "{which}");
        }
    }
    Ok(())
}

/// The one who had the password would see what the other customer has.
#[test]
fn a_password_does_not_go_over_to_another() -> Res<()> {
    for which in 0..3 {
        let mut shop = Shop::new()?;
        let (gap, eul, place) = (shop.gap.clone(), shop.eul.clone(), shop.channel);
        let code = shop.work(|tx| {
            let code = member::invite(tx, gap.member)?;
            if which > 0 {
                member::set_password(tx, gap.member, "hash")?;
            }
            Ok(code)
        })?;
        shop.work(|tx| match which {
            // The person goes to work for another customer.
            2 => tx.set(partner::MODEL, gap.person, "parent_id", eul.customer),
            _ => {
                let vals = vals! {
                    "name" => "다른 사람", "type" => "contact", "parent_id" => eul.customer,
                };
                let other = tx.create(partner::MODEL, vals)?;
                tx.set(member::MODEL, gap.member, "partner_id", other)
            }
        })?;
        let customer = shop.work(|tx| tx.link(member::MODEL, gap.member, "customer_id"))?;
        assert_eq!(customer, Some(eul.customer));
        assert_eq!(
            shop.work(|tx| member::invited(tx, place, &code))?,
            None,
            "{which}"
        );
        let found = shop.work(|tx| member::entrance(tx, gap.member, place))?;
        assert!(found.is_none(), "{which}");
    }
    Ok(())
}

#[test]
fn an_invitation_is_good_once_and_for_a_week() -> Res<()> {
    for mut shop in Shop::each()? {
        let (id, place) = (shop.gap.member, shop.channel);
        let first = shop.work(|tx| member::invite(tx, id))?;
        let second = shop.work(|tx| member::invite(tx, id))?;
        let wrong = second.replace('a', "b");
        let other = second.replace(&format!("_i{id}_"), &format!("_i{}_", shop.eul.member));
        for code in [
            "",
            "x",
            "madang_i",
            "madang_i1",
            first.as_str(),
            other.as_str(),
        ] {
            assert_eq!(
                shop.work(|tx| member::invited(tx, place, code))?,
                None,
                "{code}"
            );
        }
        if wrong != second {
            assert_eq!(shop.work(|tx| member::invited(tx, place, &wrong))?, None);
        }
        assert_eq!(
            shop.work(|tx| member::invited(tx, place, &second))?,
            Some(id)
        );
        // The code itself is nowhere.
        let kept = shop.work(|tx| tx.text(member::MODEL, id, "invite_hash"))?;
        assert!(!kept.is_empty() && !second.contains(&kept));
        shop.work(|tx| member::set_password(tx, id, "other"))?;
        assert_eq!(shop.work(|tx| member::invited(tx, place, &second))?, None);
        let late = shop.work(|tx| member::invite(tx, id))?;
        shop.work(|tx| {
            let now = tx.now();
            tx.set(member::MODEL, id, "invited_until", now)
        })?;
        assert_eq!(shop.work(|tx| member::invited(tx, place, &late))?, None);
        let again = shop.work(|tx| member::invite(tx, id))?;
        assert_eq!(shop.work(member::drop_invites)?, 1);
        assert_eq!(shop.work(|tx| member::invited(tx, place, &again))?, None);
    }
    Ok(())
}

#[test]
fn who_can_be_a_member() -> Res<()> {
    for mut shop in Shop::each()? {
        let (gap, place, seller) = (shop.gap.clone(), shop.channel, shop.seller);
        let mut make = |partner: i64, email: &str| {
            let vals =
                vals! { "partner_id" => partner, "channel_ids" => vec![place], "email" => email };
            shop.work(|tx| tx.create(member::MODEL, vals))
        };
        assert!(make(gap.customer, "a@example.com").is_err());
        for email in [
            "",
            "kim",
            "Kim@example.com",
            "gap@example.com",
            "k im@example.com",
        ] {
            assert!(make(gap.person, email).is_err(), "{email}");
        }
        let second = make(gap.person, "kim@example.com")?;
        // A seller sees them and changes nothing.
        let seller = Ctx::user(seller);
        assert_eq!(
            shop.db
                .run(&seller, |tx| tx.count(member::MODEL, Domain::All))?,
            3
        );
        assert!(
            shop.db
                .run(&seller, |tx| member::invite(tx, second))
                .is_err()
        );
        let role = vals! { "sees_prices" => false };
        assert!(
            shop.work(|tx| tx.write(member::MODEL, &[second], role))
                .is_err()
        );
    }
    Ok(())
}
