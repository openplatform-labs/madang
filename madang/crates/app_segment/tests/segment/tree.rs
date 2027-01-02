//! The segments themselves, and what gives the first one.

use crate::setup::*;
use app_account::entry;

#[test]
fn documents_stand_on_leaves() -> Res<()> {
    let (mut db, _) = db()?;
    let firm = step(&mut db, |tx| {
        let firm = firm(tx)?;
        let made = cost(tx, "6010", 1000, Some(firm.machines), TODAY)?;
        entry::post(tx, &[made])?;
        Ok(firm)
    })?;
    let below = step(&mut db, |tx| {
        let company = tx.xid("base.company")?;
        let vals =
            vals! { "name" => "아래", "parent_id" => firm.machines, "company_id" => company };
        tx.create(SEGMENT, vals)
    });
    assert!(refusal(below).contains("아래에 부문을 둘 수 없습니다"));
    let above = step(&mut db, |tx| {
        let above = segment(tx, "제조")?;
        tx.set(SEGMENT, firm.machines, "parent_id", above)?;
        assert_eq!(
            tx.text(SEGMENT, firm.machines, "full_name")?,
            "제조 / 설비사업부"
        );
        Ok(above)
    })?;
    let chosen = step(&mut db, |tx| {
        cost(tx, "6010", 1000, Some(above), TODAY).map(|_| ())
    });
    assert!(refusal(chosen).contains("고를 수 없습니다"));
    let gone = step(&mut db, |tx| tx.delete(SEGMENT, &[firm.machines]));
    assert!(gone.is_err());
    db.audit()
}

#[test]
fn an_archived_one_takes_only_what_follows() -> Res<()> {
    let (mut db, _) = db()?;
    let (firm, made) = step(&mut db, |tx| {
        let firm = firm(tx)?;
        let made = sell(
            tx,
            vals! { "partner_id" => firm.customer },
            vals! {
                "product_id" => firm.work, "quantity" => 1, "unit_price" => 100, OF => firm.machines,
            },
        )?;
        Ok((firm, made))
    })?;
    let common = step(&mut db, |tx| tx.set(SEGMENT, firm.common, "active", false));
    assert!(refusal(common).contains("공통 부문"));
    let parts = step(&mut db, |tx| tx.set(SEGMENT, firm.parts, "active", false));
    assert!(refusal(parts).contains("처음 부문"));
    step(&mut db, |tx| {
        tx.set(SEGMENT, firm.machines, "active", false)
    })?;
    let chosen = step(&mut db, |tx| {
        cost(tx, "6010", 1000, Some(firm.machines), TODAY).map(|_| ())
    });
    assert!(refusal(chosen).contains("보관한 부문"));
    step(&mut db, |tx| {
        tx.run_action(MOVE, "reverse", &[made], &vals! { "date" => day(TODAY) })?;
        let item = counted(tx, made)?[0];
        let back = tx.find(ITEM, field("refund_of").eq(item))?.unwrap();
        assert_eq!(of(tx, ITEM, back)?, Some(firm.machines));
        Ok(())
    })?;
    db.audit()
}

#[test]
fn companies_keep_to_themselves() -> Res<()> {
    let (mut db, _) = db()?;
    let (firm, other) = step(&mut db, |tx| {
        let firm = firm(tx)?;
        let company = tx.create("res.company", vals! { "name" => "다른 회사" })?;
        let vals = vals! { "name" => "남의 부문", "company_id" => company };
        Ok((firm, tx.create(SEGMENT, vals)?))
    })?;
    let chosen = step(&mut db, |tx| {
        cost(tx, "6010", 1000, Some(other), TODAY).map(|_| ())
    });
    assert!(refusal(chosen).contains("다른 회사"));
    let goods = step(&mut db, |tx| tx.xid("base.category/goods"))?;
    let given = step(&mut db, |tx| {
        let services = tx.xid("base.category/service")?;
        first(tx, "category", services, other)
    });
    assert!(refusal(given).contains("다른 회사"));
    let common = step(&mut db, |tx| begin(tx, "2026-12-01", Some(other)));
    assert!(refusal(common).contains("다른 회사"));
    let moved = step(&mut db, |tx| {
        let company = tx.link(SEGMENT, other, "company_id")?;
        tx.set(SEGMENT, firm.parts, "company_id", company)
    });
    assert!(refusal(moved).contains("바꿀 수 없습니다"));
    // The same category may say another thing there.
    step(&mut db, |tx| {
        let company = tx.link(SEGMENT, other, "company_id")?;
        let vals = vals! {
            "by" => "category", "category_id" => goods, "company_id" => company, OF => other,
        };
        tx.create(FIRST, vals)
    })?;
    db.audit()
}

#[test]
fn a_first_segment_says_one_thing_once() -> Res<()> {
    let (mut db, _) = db()?;
    let firm = step(&mut db, firm)?;
    let twice = step(&mut db, |tx| {
        let goods = tx.xid("base.category/goods")?;
        first(tx, "category", goods, firm.machines)
    });
    assert!(refusal(twice).contains("이미 정했습니다"));
    let both = step(&mut db, |tx| {
        let id = tx.find(FIRST, Domain::All)?.unwrap();
        let rent = tx.xid("account.account/6100")?;
        tx.set(FIRST, id, "account_id", rent)
    });
    assert!(refusal(both).contains("하나만"));
    let stock = step(&mut db, |tx| {
        let bank = tx.xid("account.account/1020")?;
        first(tx, "account", bank, firm.common)
    });
    assert!(refusal(stock).contains("고를 수 없습니다"));
    db.audit()
}
