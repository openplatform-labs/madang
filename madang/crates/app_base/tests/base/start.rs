//! What a new installation begins with.

use crate::setup::empty;
use app_base::user::members;
use mbase::Res;
use mkernel::*;

#[test]
fn a_new_installation_has_a_company_and_an_administrator() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let company = tx.xid("base.company")?;
        for (path, value) in [
            ("currency_id.name", "KRW"),
            ("country_id.code", "KR"),
            ("partner_id.name", "내 회사"),
        ] {
            assert_eq!(tx.text("res.company", company, path)?, value, "{path}");
        }
        assert_eq!(members(tx, "base.system")?, [tx.xid("base.admin")?]);
        assert!(tx.text("res.users", 2, "password")?.is_empty());
        Ok(())
    })?;
    db.audit()
}

#[test]
fn provinces_follow_the_current_names() -> Res<()> {
    let mut db = empty()?;
    db.run(&Ctx::system(), |tx| {
        let korean = field("country_id.code").eq("KR");
        assert_eq!(tx.count("res.country.state", korean)?, 17);
        Ok(())
    })
}
