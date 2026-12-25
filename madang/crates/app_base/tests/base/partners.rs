use crate::setup::{child, empty, partner, refusal, user};
use app_base::partner::number::{check_digit, parse};
use mbase::{Error, Res};
use mkernel::*;

/// No tax office has the number 000, so nobody has this one.
const NUMBER: &str = "000-12-34560";

#[test]
fn the_last_digit_checks_the_others() {
    // Worked out by hand: 0·1 + 0·3 + 0·7 + 1·1 + 2·3 + 3·7 + 4·1 + 5·3 + 6·5 = 77, plus 3 for the tens of 30.
    assert_eq!(check_digit(&[0, 0, 0, 1, 2, 3, 4, 5, 6]), Some(0));
    assert_eq!(parse("0001234560").as_deref(), Some("000-12-34560"));
    assert_eq!(parse(" 000-12 34560 ").as_deref(), Some("000-12-34560"));
    // Worked out by a second program.
    for (first, last) in [
        ([9, 9, 9, 9, 9, 9, 9, 9, 9], 7),
        ([1, 0, 0, 0, 0, 0, 0, 0, 9], 0),
        ([9, 0, 9, 0, 9, 0, 9, 0, 9], 3),
        ([0, 0, 0, 0, 0, 0, 0, 0, 1], 5),
    ] {
        assert_eq!(check_digit(&first), Some(last), "{first:?}");
    }
}

#[test]
fn one_wrong_digit_or_two_swapped_ones_are_noticed() {
    let right = [0, 0, 0, 1, 2, 3, 4, 5, 6, 0];
    for place in 0..right.len() {
        for digit in 0..10 {
            let mut typed = right;
            if let Some(it) = typed.get_mut(place) {
                *it = digit;
            }
            let text: String = typed.iter().map(|digit| digit.to_string()).collect();
            assert_eq!(parse(&text).is_some(), typed == right, "{text}");
        }
    }
    assert_eq!(parse("0002134560"), None);
}

#[test]
fn what_is_no_number_is_none() {
    for text in [
        "",
        "000-12-3456",
        "000-12-345600",
        "가나다",
        "000-12-3456A",
        "000-00-00000",
    ] {
        assert_eq!(parse(text), None, "{text}");
    }
}

#[test]
fn a_number_is_checked_and_written_the_usual_way() -> Res<()> {
    let mut db = empty()?;
    let shop = db.run(&Ctx::system(), |tx| {
        let vals = vals! { "name" => "가상상사", "business_number" => "0001234560" };
        let shop = tx.create("res.partner", vals)?;
        Ok(shop)
    })?;
    db.run(&Ctx::system(), |tx| {
        let number = tx.text("res.partner", shop, "business_number")?;
        assert_eq!(number, "000-12-34560");
        let found = tx.suggest("res.partner", "0001234", Domain::All, 5)?;
        assert_eq!(found.first().map(|(id, _)| *id), Some(shop));
        Ok(())
    })?;
    let wrong = db.run(&Ctx::system(), |tx| {
        tx.set("res.partner", shop, "business_number", "000-12-34561")
    });
    assert!(refusal(wrong).contains("사업자등록번호"));
    db.audit()
}

#[test]
fn a_foreign_number_is_only_tidied() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let japan = tx.xid("base.country/JP")?;
        let vals =
            vals! { "name" => "Kakuu KK", "country_id" => japan, "business_number" => " t1234 " };
        let shop = tx.create("res.partner", vals)?;
        assert_eq!(tx.text("res.partner", shop, "business_number")?, "T1234");
        Ok(())
    })
}

#[test]
fn a_second_partner_with_the_same_number_is_only_pointed_out() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let first = partner(tx, "가상상사")?;
        tx.set("res.partner", first, "business_number", NUMBER)?;
        assert!(!tx.flag("res.partner", first, "has_same_number")?);
        let second = partner(tx, "가상상사 물류")?;
        tx.set("res.partner", second, "business_number", NUMBER)?;
        assert!(tx.flag("res.partner", first, "has_same_number")?);
        // Its own contacts have the same number by design.
        child(tx, second, "contact", "김모의")?;
        tx.set("res.partner", first, "business_number", "")?;
        assert!(!tx.flag("res.partner", second, "has_same_number")?);
        Ok(())
    })?;
    db.audit()
}

#[test]
fn an_archived_partner_with_the_same_number_is_pointed_out_too() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let old = partner(tx, "옛 가상상사")?;
        tx.set("res.partner", old, "business_number", NUMBER)?;
        tx.set("res.partner", old, "active", false)?;
        let new = partner(tx, "새 가상상사")?;
        tx.set("res.partner", new, "business_number", NUMBER)?;
        assert!(tx.flag("res.partner", new, "has_same_number")?);
        Ok(())
    })
}

#[test]
fn the_people_of_an_archived_company_are_archived_with_it() -> Res<()> {
    let mut db = empty()?;
    let (shop, store, person) = db.run(&Ctx::system(), |tx| {
        let shop = partner(tx, "가상상사")?;
        let store = child(tx, shop, "delivery", "창고")?;
        let person = child(tx, store, "contact", "김모의")?;
        tx.set("res.partner", shop, "active", false)?;
        for id in [store, person] {
            assert!(!tx.flag("res.partner", id, "active")?);
        }
        Ok((shop, store, person))
    })?;
    // Who of them still works there, only the user knows.
    db.run(&Ctx::system(), |tx| {
        tx.set("res.partner", shop, "active", true)?;
        for id in [store, person] {
            assert!(!tx.flag("res.partner", id, "active")?);
        }
        Ok(())
    })?;
    db.audit()
}

#[test]
fn the_top_of_the_tree_is_who_we_trade_with() -> Res<()> {
    let mut db = empty()?;
    let (shop, branch, person) = db.run(&Ctx::system(), |tx| {
        let shop = partner(tx, "가상상사")?;
        let branch = child(tx, shop, "other", "부산 지점")?;
        let person = child(tx, branch, "contact", "김모의")?;
        for id in [shop, branch, person] {
            let top = tx.link("res.partner", id, "commercial_id")?;
            assert_eq!(top, Some(shop));
        }
        assert_eq!(tx.label("res.partner", person)?, "가상상사, 김모의");
        Ok((shop, branch, person))
    })?;
    let ring = db.run(&Ctx::system(), |tx| {
        tx.write(
            "res.partner",
            &[shop],
            vals! { "parent_id" => person, "type" => "contact" },
        )
    });
    assert!(refusal(ring).contains("소속 회사"));
    db.run(&Ctx::system(), |tx| {
        // The branch becomes a company of its own and takes its people along.
        let alone = vals! { "parent_id" => Value::Null, "type" => "company" };
        tx.write("res.partner", &[branch], alone)?;
        let top = tx.link("res.partner", person, "commercial_id")?;
        assert_eq!(top, Some(branch));
        assert_eq!(tx.label("res.partner", person)?, "부산 지점, 김모의");
        Ok(())
    })?;
    db.audit()
}

#[test]
fn everyone_below_has_the_number_of_the_top() -> Res<()> {
    let mut db = empty()?;
    let person = db.run(&Ctx::system(), |tx| {
        let shop = partner(tx, "가상상사")?;
        let branch = child(tx, shop, "other", "지점")?;
        let person = child(tx, branch, "contact", "김모의")?;
        tx.set("res.partner", shop, "business_number", NUMBER)?;
        assert_eq!(tx.text("res.partner", person, "business_number")?, NUMBER);
        tx.set("res.partner", shop, "business_number", "")?;
        assert!(
            tx.text("res.partner", person, "business_number")?
                .is_empty()
        );
        Ok(person)
    })?;
    let own = db.run(&Ctx::system(), |tx| {
        tx.set("res.partner", person, "business_number", NUMBER)
    });
    assert!(refusal(own).contains("소속 회사에서"));
    db.audit()
}

#[test]
fn a_contact_needs_a_name_and_an_address_does_not() -> Res<()> {
    let mut db = empty()?;
    let shop = db.run(&Ctx::system(), |tx| partner(tx, "가상상사"))?;
    db.run(&Ctx::system(), |tx| {
        let place = child(tx, shop, "delivery", "")?;
        assert_eq!(tx.label("res.partner", place)?, "가상상사, 배송지");
        Ok(())
    })?;
    let nameless = db.run(&Ctx::system(), |tx| child(tx, shop, "contact", " "));
    assert!(refusal(nameless).contains("이름"));
    let orphan = db.run(&Ctx::system(), |tx| {
        tx.create(
            "res.partner",
            vals! { "name" => "김모의", "type" => "contact" },
        )
    });
    assert!(refusal(orphan).contains("소속 회사"));
    Ok(())
}

#[test]
fn only_partners_at_the_top_get_a_code() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let first = partner(tx, "가상상사")?;
        let person = child(tx, first, "contact", "김모의")?;
        let second = partner(tx, "모의산업")?;
        Ok((first, person, second))
    })
    .and_then(|(first, person, second)| {
        db.run(&Ctx::system(), |tx| {
            assert_eq!(tx.text("res.partner", first, "code")?, "C00001");
            assert_eq!(tx.text("res.partner", second, "code")?, "C00002");
            assert!(tx.text("res.partner", person, "code")?.is_empty());
            Ok(())
        })
    })
}

#[test]
fn who_works_elsewhere_does_not_see_our_partners() -> Res<()> {
    let mut db = empty()?;
    let (ours, shared, reader, manager) = db.run(&Ctx::system(), |tx| {
        let here = tx.xid("base.company")?;
        let vals = vals! { "name" => "우리만", "company_id" => here };
        let ours = tx.create("res.partner", vals)?;
        child(tx, ours, "contact", "김모의")?;
        let shared = partner(tx, "모두")?;
        let there = tx.create("res.company", vals! { "name" => "다른 회사" })?;
        let reader = user(tx, "reader", &["base.user"])?;
        let manager = user(tx, "manager", &["base.partner_manager"])?;
        let moved = vals! { "company_ids" => vec![there], "company_id" => there };
        tx.write("res.users", &[reader], moved)?;
        Ok((ours, shared, reader, manager))
    })?;
    db.run(&Ctx::user(reader), |tx| {
        let seen = tx.search(
            "res.partner",
            field("name").is_in(["우리만", "모두", "김모의"]),
        )?;
        assert_eq!(seen, [shared]);
        Ok(())
    })?;
    let read = db.run(&Ctx::user(reader), |tx| {
        tx.text("res.partner", ours, "name")
    });
    assert!(matches!(read, Err(Error::Access(_))));
    let write = |tx: &mut Tx| tx.set("res.partner", shared, "phone", "02-0000-0000");
    assert!(matches!(
        db.run(&Ctx::user(reader), write),
        Err(Error::Access(_))
    ));
    db.run(&Ctx::user(manager), write)
}
