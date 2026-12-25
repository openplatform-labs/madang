use crate::setup::{Office, refusal};
use app_hr::{department, employee};
use mbase::{Error, Res};
use mkernel::*;

#[test]
fn a_department_is_called_by_its_whole_path() -> Res<()> {
    let office = Office::new()?;
    let sales = office.department("영업부", None)?;
    let first = office.department("영업1팀", Some(sales))?;
    office.as_user(office.boss, |tx| {
        assert_eq!(tx.label(department::MODEL, first)?, "영업부 / 영업1팀");
        tx.set(department::MODEL, sales, "name", "국내영업부")?;
        assert_eq!(tx.label(department::MODEL, first)?, "국내영업부 / 영업1팀");
        Ok(())
    })?;
    let circle = office.as_user(office.boss, |tx| {
        tx.set(department::MODEL, sales, "parent_id", first)
    });
    assert!(matches!(circle, Err(Error::Invalid(_))), "{circle:?}");
    let twice = refusal(office.department("영업1팀", None));
    assert!(twice.starts_with("'이름'이 같은 부서"), "{twice}");
    Ok(())
}

#[test]
fn a_department_with_people_stays() -> Res<()> {
    let office = Office::new()?;
    let sales = office.department("영업부", None)?;
    let kim = office.person("김모의")?;
    let archive = |id: i64| {
        office.as_user(office.boss, |tx| {
            tx.set(department::MODEL, id, "active", false)
        })
    };
    office.as_user(office.boss, |tx| {
        tx.set(employee::MODEL, kim, "department_id", sales)
    })?;
    assert_eq!(
        refusal(archive(sales)),
        "'영업부'에 재직 중인 사원이 1명 있습니다. 먼저 다른 부서로 옮기십시오."
    );
    let deleted = office.as_user(office.boss, |tx| tx.delete(department::MODEL, &[sales]));
    assert!(matches!(deleted, Err(Error::Invalid(_))), "{deleted:?}");
    // Who left keeps the department, and that doesn't hold it back.
    office.leave_today(office.boss, kim)?;
    archive(sales)?;
    office.system(|tx| {
        assert_eq!(tx.link(employee::MODEL, kim, "department_id")?, Some(sales));
        Ok(())
    })?;
    let new = office.as_user(office.boss, |tx| {
        let vals = vals! { "name" => "이새로", "department_id" => sales };
        tx.create(employee::MODEL, vals)
    });
    assert!(matches!(new, Err(Error::Invalid(_))), "{new:?}");
    Ok(())
}

/// Else somebody could come back into a department that nobody sees.
#[test]
fn nobody_comes_back_into_an_archived_department() -> Res<()> {
    let office = Office::new()?;
    let sales = office.department("영업부", None)?;
    let kim = office.person("김모의")?;
    office.as_user(office.boss, |tx| {
        tx.set(employee::MODEL, kim, "department_id", sales)
    })?;
    office.leave_today(office.boss, kim)?;
    office.as_user(office.boss, |tx| {
        tx.set(department::MODEL, sales, "active", false)
    })?;
    let back = office.act(office.boss, kim, "come_back", vals! {});
    assert!(refusal(back).contains("보관한 부서"));
    office.as_user(office.boss, |tx| {
        tx.set(employee::MODEL, kim, "department_id", Value::Null)
    })?;
    office.act(office.boss, kim, "come_back", vals! {})?;
    Ok(())
}

#[test]
fn what_is_below_an_archived_department_goes_first() -> Res<()> {
    let office = Office::new()?;
    let sales = office.department("영업부", None)?;
    let first = office.department("영업1팀", Some(sales))?;
    let archive = |ids: &[i64]| {
        let ids = ids.to_vec();
        office.as_user(office.boss, move |tx| {
            tx.write(department::MODEL, &ids, vals! { "active" => false })
        })
    };
    assert_eq!(
        refusal(archive(&[sales])),
        "'영업1팀'의 상위 부서는 사용 중이어야 합니다."
    );
    archive(&[sales, first])
}

#[test]
fn departments_of_two_companies_dont_mix() -> Res<()> {
    let office = Office::new()?;
    let other = office.second_company()?;
    let sales = office.department("영업부", None)?;
    let kim = office.person("김모의")?;
    office.system(|tx| {
        // The same name is fine over there.
        let vals = vals! { "name" => "영업부", "company_id" => other };
        tx.create(department::MODEL, vals)
    })?;
    let child = office.system(|tx| {
        let vals = vals! { "name" => "셋째", "company_id" => other, "parent_id" => sales };
        tx.create(department::MODEL, vals)
    });
    assert!(matches!(child, Err(Error::Invalid(_))), "{child:?}");
    office.as_user(office.boss, |tx| {
        tx.set(employee::MODEL, kim, "department_id", sales)
    })?;
    let moved = office.system(|tx| tx.set(department::MODEL, sales, "company_id", other));
    assert!(matches!(moved, Err(Error::Invalid(_))), "{moved:?}");
    let moved = office.system(|tx| tx.set(employee::MODEL, kim, "company_id", other));
    assert!(matches!(moved, Err(Error::Invalid(_))), "{moved:?}");
    // The manager works in the first company only, and sees nothing of the other.
    office.as_user(office.boss, |tx| {
        assert_eq!(tx.search(department::MODEL, Domain::All)?, [sales]);
        Ok(())
    })
}
