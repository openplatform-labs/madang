use crate::setup::{empty, refusal, user};
use app_base::user::{give_admin, members};
use mbase::{Error, Res};
use mkernel::*;

const LAST_ADMIN: &str = "시스템 관리자가 한 명은";

#[test]
fn somebody_can_always_manage_the_users() -> Res<()> {
    let mut db = empty()?;
    let (admin, system, staff) = db.run(&Ctx::system(), |tx| {
        let system = tx.xid("group/base.system")?;
        let staff = tx.xid("group/base.user")?;
        Ok((tx.xid("base.admin")?, system, staff))
    })?;
    let archived = db.run(&Ctx::system(), |tx| {
        tx.set("res.users", admin, "active", false)
    });
    assert!(refusal(archived).contains(LAST_ADMIN));
    let demoted = db.run(&Ctx::system(), |tx| {
        tx.set("res.users", admin, "group_ids", vec![staff])
    });
    assert!(refusal(demoted).contains(LAST_ADMIN));

    // Another way to be one is a group that implies it.
    let (boss, owners) = db.run(&Ctx::system(), |tx| {
        let vals = vals! { "code" => "owner", "name" => "대표", "implied_ids" => vec![system] };
        let owners = tx.create("res.groups", vals)?;
        let boss = tx.create(
            "res.users",
            vals! { "name" => "대표", "login" => "boss", "group_ids" => vec![owners] },
        )?;
        tx.set("res.users", admin, "active", false)?;
        assert_eq!(members(tx, "base.system")?, [boss]);
        Ok((boss, owners))
    })?;
    let weakened = db.run(&Ctx::system(), |tx| {
        tx.set("res.groups", owners, "implied_ids", vec![staff])
    });
    assert!(refusal(weakened).contains(LAST_ADMIN));
    let deleted = db.run(&Ctx::system(), |tx| tx.delete("res.users", &[boss]));
    assert!(refusal(deleted).contains(LAST_ADMIN));
    db.audit()
}

#[test]
fn nobody_locks_themselves_out() -> Res<()> {
    let mut db = empty()?;
    let boss = db.run(&Ctx::system(), |tx| user(tx, "boss", &["base.system"]))?;
    let own = db.run(&Ctx::admin(boss), |tx| {
        tx.set("res.users", boss, "active", false)
    });
    assert!(refusal(own).contains("자기 계정"));
    Ok(())
}

#[test]
fn a_new_user_starts_as_staff_in_the_present_company() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let vals = vals! { "name" => "김모의", "login" => "kim" };
        let kim = tx.create("res.users", vals)?;
        assert_eq!(
            tx.links("res.users", kim, "group_ids")?,
            [tx.xid("group/base.user")?]
        );
        let company = tx.link("res.users", kim, "company_id")?;
        assert_eq!(company, Some(tx.xid("base.company")?));
        Ok(())
    })?;
    let spaced = db.run(&Ctx::system(), |tx| user(tx, "kim mo", &["base.user"]));
    assert!(refusal(spaced).contains("빈칸"));
    Ok(())
}

#[test]
fn staff_change_only_their_own_password() -> Res<()> {
    let mut db = empty()?;
    let (kim, lee, boss) = db.run(&Ctx::system(), |tx| {
        Ok((
            user(tx, "kim", &["base.user"])?,
            user(tx, "lee", &["base.user"])?,
            user(tx, "boss", &["base.system"])?,
        ))
    })?;
    let act = |action: &'static str, whom: i64| {
        move |tx: &mut Tx| {
            let vals = vals! { "password" => "a finished hash" };
            tx.run_action("res.users", action, &[whom], &vals)
        }
    };
    db.run(&Ctx::user(kim), act("change_password", kim))?;
    let others = db.run(&Ctx::user(kim), act("change_password", lee));
    assert!(others.is_err());
    let forced = db.run(&Ctx::user(kim), act("reset_password", lee));
    assert!(matches!(forced, Err(Error::Access(_))), "{forced:?}");
    db.run(&Ctx::admin(boss), act("reset_password", lee))?;
    let empty_hash = db.run(&Ctx::user(kim), |tx| {
        tx.run_action("res.users", "change_password", &[kim], &vals! {})
    });
    assert!(refusal(empty_hash).contains("새 비밀번호"));
    db.run(&Ctx::system(), |tx| {
        for (id, expected) in [
            (kim, "a finished hash"),
            (lee, "a finished hash"),
            (boss, ""),
        ] {
            assert_eq!(tx.text("res.users", id, "password")?, expected);
        }
        Ok(())
    })?;
    let peek = db.run(&Ctx::admin(boss), |tx| {
        tx.text("res.users", kim, "password")
    });
    assert!(matches!(peek, Err(Error::Access(_))));
    // Staff can't give themselves rights either.
    let raised = db.run(&Ctx::user(kim), |tx| {
        let system = tx.xid("group/base.system")?;
        tx.set("res.users", kim, "group_ids", vec![system])
    });
    assert!(matches!(raised, Err(Error::Access(_))));
    db.audit()
}

#[test]
fn a_module_can_let_the_administrator_in() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let admin = tx.xid("base.admin")?;
        let before = tx.links("res.users", admin, "group_ids")?.len();
        give_admin(tx, &["base.user"])?;
        let after = tx.links("res.users", admin, "group_ids")?.len();
        assert_eq!(after, before + 1);
        Ok(())
    })
}
