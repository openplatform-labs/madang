use app_hr::employee;
use mbase::Res;
use mkernel::*;

#[test]
fn the_demo_has_people_with_and_without_accounts() -> Res<()> {
    let app = mui::testing::open(&[app_base::MODULE, app_hr::MODULE])?;
    app.run(&Ctx::system(), app_hr::demo::load)?;
    // A second call changes nothing.
    app.run(&Ctx::system(), app_hr::demo::load)?;
    app.run(&Ctx::system(), |tx| {
        assert_eq!(tx.count(employee::MODEL, Domain::All)?, 9);
        assert_eq!(tx.count(employee::MODEL, employee::working())?, 8);
        let kim = app_hr::demo::employee(tx, "김영업")?;
        assert_eq!(tx.text(employee::MODEL, kim, "user_id.login")?, "sales");
        assert_eq!(
            tx.text(employee::MODEL, kim, "department_id.full_name")?,
            "영업부 / 영업1팀"
        );
        Ok(())
    })
}
