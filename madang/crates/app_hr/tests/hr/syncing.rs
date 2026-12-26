//! What a synchronization leaves in the office.

use crate::ad::{Ad, SALES, USERS, approve, connect, link, man, map_sales, on_run, told, waiting};
use crate::setup::{Office, is_denied, refusal};
use app_hr::directory::{self, End, Kind, PERSON, RUN};
use app_hr::{department, employee};
use mbase::{Json, Res};
use mkernel::*;

struct World {
    office: Office,
    directory: i64,
    ad: Ad,
}

impl World {
    /// Two with accounts, one without, all approved.
    fn new() -> Res<World> {
        let office = Office::new()?;
        let directory = connect(&office)?;
        let mut ad = Ad::new();
        ad.add_user(
            man("kim", "김모의")
                .with("department", "영업부")
                .with("title", "과장")
                .with("email", "kim@mosang.example"),
        );
        ad.add_user(man("lee", "이모의").with("manager", "id-kim"));
        ad.add(man("park", "박모의"));
        ad.settle(&office, directory)?;
        Ok(World {
            office,
            directory,
            ad,
        })
    }

    fn send(&self) -> Res<End> {
        self.ad.send(&self.office, self.directory)
    }

    fn employee(&self, login: &str) -> Res<i64> {
        let key = format!("id-{login}");
        self.office.system(|tx| {
            let link = tx.find(PERSON, field("key").eq(key.as_str()))?;
            let employee = tx.link(PERSON, link.expect("not linked"), "employee_id")?;
            Ok(employee.expect("no employee"))
        })
    }

    fn account(&self, login: &str) -> Res<i64> {
        let id = self.employee(login)?;
        let account = self
            .office
            .system(|tx| tx.link(employee::MODEL, id, "user_id"))?;
        Ok(account.expect("no account"))
    }

    fn groups(&self, login: &str) -> Res<Vec<String>> {
        let account = self.account(login)?;
        self.office.system(|tx| {
            let mut codes = Vec::new();
            for group in tx.links("res.users", account, "group_ids")? {
                codes.push(tx.text("res.groups", group, "code")?);
            }
            codes.sort();
            Ok(codes)
        })
    }

    fn text(&self, login: &str, path: &str) -> Res<String> {
        let id = self.employee(login)?;
        self.office.system(|tx| tx.text(employee::MODEL, id, path))
    }

    fn dump(&self) -> Res<String> {
        self.office.system(|tx| tx.dump())
    }
}

#[test]
fn the_first_one_waits_and_then_makes_everybody() -> Res<()> {
    let office = Office::new()?;
    let directory = connect(&office)?;
    let mut ad = Ad::new();
    ad.add_user(man("Kim", "김모의").with("department", "영업부"));
    ad.add_user(man("lee", "이모의").with("manager", "id-Kim"));
    let before = office.system(|tx| tx.count(employee::MODEL, Domain::All))?;
    assert_eq!(ad.send(&office, directory)?, End::Waiting);
    let after = office.system(|tx| tx.count(employee::MODEL, Domain::All))?;
    assert_eq!(before, after);
    assert!(is_denied(approve(&office, office.boss)));
    assert!(matches!(
        approve(&office, office.admin)?,
        Outcome::Notice(_)
    ));
    office.system(|tx| {
        let lee = tx
            .find(employee::MODEL, field("name").eq("이모의"))?
            .unwrap();
        assert_eq!(tx.text(employee::MODEL, lee, "manager_id.name")?, "김모의");
        let boss = tx.link(employee::MODEL, lee, "manager_id")?.unwrap();
        assert_eq!(
            tx.text(employee::MODEL, boss, "department_id.name")?,
            "영업부"
        );
        // In small letters, without a password, and with nothing but what everybody has.
        let account = tx.link(employee::MODEL, boss, "user_id")?.unwrap();
        assert_eq!(tx.text("res.users", account, "login")?, "kim");
        assert_eq!(tx.text("res.users", account, "password")?, "");
        let groups = tx.links("res.users", account, "group_ids")?;
        assert_eq!(groups.len(), 1);
        // What was sent is gone.
        assert_eq!(tx.count("hr.sync.part", Domain::All)?, 0);
        Ok(())
    })
}

#[test]
fn the_second_one_writes_nothing() -> Res<()> {
    let world = World::new()?;
    let before = world.dump()?;
    assert_eq!(world.send()?, End::Same);
    let after = world.dump()?;
    // The numbers of the records that came and went have moved on, and the time of the last success is the same here.
    let still = |dump: &str| -> Vec<String> {
        let lines = dump.lines().filter(|line| !line.contains(" next "));
        lines.map(str::to_string).collect()
    };
    assert_eq!(still(&before), still(&after));
    Ok(())
}

#[test]
fn a_change_there_is_a_change_here() -> Res<()> {
    let mut world = World::new()?;
    let kim = world.ad.man("id-kim");
    *kim = kim
        .clone()
        .with("title", "차장")
        .with("department", "기획부");
    kim.login = "kim2".to_string();
    assert_eq!(world.send()?, End::Applied);
    assert_eq!(world.text("kim", "title")?, "차장");
    assert_eq!(world.text("kim", "department_id.name")?, "기획부");
    assert_eq!(world.text("kim", "user_id.login")?, "kim2");
    let (changes, _) = told(&world.office, "김모의")?;
    assert!(changes.contains("직책: 과장 → 차장"), "{changes}");
    assert!(changes.contains("로그인: kim → kim2"), "{changes}");
    let account = world.account("kim")?;
    world.office.system(|tx| {
        let history = tx.history("res.users", account)?;
        let told = history
            .iter()
            .any(|entry| format!("{entry:?}").contains("'본사 AD' 동기화"));
        assert!(told, "the account knows where it comes from");
        Ok(())
    })
}

#[test]
fn who_is_disabled_leaves_at_once_and_comes_back() -> Res<()> {
    let mut world = World::new()?;
    let (kim, account) = (world.employee("kim")?, world.account("kim")?);
    let office = &world.office;
    office.system(|tx| tx.set("res.users", account, "password", "a hash"))?;
    world.ad.man("id-kim").is_active = false;
    assert_eq!(world.ad.send(office, world.directory)?, End::Applied);
    assert!(!office.is_active(account)?);
    assert!(office.as_user(account, |_| Ok(())).is_err());
    office.system(|tx| {
        assert_eq!(tx.text(employee::MODEL, kim, "state")?, "left");
        assert_eq!(tx.date(employee::MODEL, kim, "left_on")?, Some(tx.today()));
        assert_eq!(tx.text("res.users", account, "password")?, "");
        Ok(())
    })?;
    assert_eq!(world.ad.send(office, world.directory)?, End::Same);
    world.ad.man("id-kim").is_active = true;
    assert_eq!(world.ad.send(office, world.directory)?, End::Applied);
    assert!(office.is_active(account)?);
    office.system(|tx| {
        assert_eq!(tx.text(employee::MODEL, kim, "state")?, "working");
        assert_eq!(tx.date(employee::MODEL, kim, "left_on")?, None);
        assert_eq!(tx.text("res.users", account, "password")?, "");
        assert!(!tx.flag("res.users", account, "closed_by_sync")?);
        Ok(())
    })
}

/// First out of the group for accounts, then out of the company, and back again.
#[test]
fn an_old_password_does_not_come_back() -> Res<()> {
    let mut world = World::new()?;
    let account = world.account("kim")?;
    let office = &world.office;
    office.system(|tx| tx.set("res.users", account, "password", "a hash"))?;
    let password = || office.system(|tx| tx.text("res.users", account, "password"));
    world.ad.quit(USERS, "id-kim");
    assert_eq!(world.ad.send(office, world.directory)?, End::Applied);
    assert_eq!(password()?, "a hash");
    world.ad.man("id-kim").is_active = false;
    assert_eq!(world.ad.send(office, world.directory)?, End::Applied);
    assert_eq!(password()?, "");
    assert_eq!(world.ad.send(office, world.directory)?, End::Same);
    world.ad.man("id-kim").is_active = true;
    world.ad.join(USERS, "id-kim");
    assert_eq!(world.ad.send(office, world.directory)?, End::Applied);
    assert!(office.is_active(account)?);
    assert_eq!(password()?, "");
    Ok(())
}

/// The number of an employee is for HR, and more people read the history of a user.
#[test]
fn the_history_of_an_account_tells_only_of_the_account() -> Res<()> {
    let mut world = World::new()?;
    let kim = world.ad.man("id-kim");
    *kim = kim.clone().with("code", "SECRET-7").with("title", "차장");
    kim.login = "kim2".to_string();
    assert_eq!(world.send()?, End::Applied);
    let account = world.account("kim")?;
    world.office.system(|tx| {
        let history = format!("{:?}", tx.history("res.users", account)?);
        assert!(history.contains("로그인: kim → kim2"), "{history}");
        assert!(
            !history.contains("SECRET-7") && !history.contains("차장"),
            "{history}"
        );
        Ok(())
    })
}

#[test]
fn who_is_gone_leaves_the_second_time() -> Res<()> {
    let mut world = World::new()?;
    let account = world.account("lee")?;
    world.ad.people.remove("id-lee");
    world.ad.quit(USERS, "id-lee");
    assert_eq!(world.send()?, End::Same);
    assert!(world.office.is_active(account)?);
    assert_eq!(world.send()?, End::Applied);
    assert!(!world.office.is_active(account)?);
    assert_eq!(world.text("lee", "state")?, "left");
    assert_eq!(world.send()?, End::Same);
    Ok(())
}

#[test]
fn a_hand_that_closes_an_account_is_stronger() -> Res<()> {
    let mut world = World::new()?;
    let account = world.account("kim")?;
    let set = |world: &World, name: &str, value: bool| {
        let office = &world.office;
        office.as_user(office.admin, |tx| tx.set("res.users", account, name, value))
    };
    set(&world, "active", false)?;
    assert_eq!(world.send()?, End::Same);
    assert!(!world.office.is_active(account)?);
    // Closed by the directory, but the administrator says that it shall stay so.
    set(&world, "active", true)?;
    world.ad.quit(USERS, "id-kim");
    assert_eq!(world.send()?, End::Applied);
    assert!(!world.office.is_active(account)?);
    assert_eq!(world.text("kim", "state")?, "working");
    set(&world, "closed_by_sync", false)?;
    world.ad.join(USERS, "id-kim");
    assert_eq!(world.send()?, End::Same);
    assert!(!world.office.is_active(account)?);
    Ok(())
}

#[test]
fn rights_follow_the_groups_and_leave_those_given_by_hand() -> Res<()> {
    let mut world = World::new()?;
    let right = map_sales(&world.office, world.directory)?;
    world.ad.join(SALES, "id-kim");
    assert_eq!(world.send()?, End::Applied);
    assert_eq!(world.groups("kim")?, ["base.user", "hr.user"]);
    // By hand to somebody else, who never was in the group.
    let lee = world.account("lee")?;
    world
        .office
        .system(|tx| app_base::user::add_groups(tx, lee, &["hr.user"]))?;
    world.ad.quit(SALES, "id-kim");
    assert_eq!(world.send()?, End::Applied);
    assert_eq!(world.groups("kim")?, ["base.user"]);
    assert_eq!(world.groups("lee")?, ["base.user", "hr.user"]);
    // What the table no longer names is taken back too.
    world.ad.join(SALES, "id-kim");
    world.send()?;
    let office = &world.office;
    office.as_user(office.admin, |tx| tx.delete(directory::RIGHT, &[right]))?;
    assert_eq!(world.send()?, End::Applied);
    assert_eq!(world.groups("kim")?, ["base.user"]);
    Ok(())
}

#[test]
fn no_group_of_the_directory_makes_administrators() -> Res<()> {
    let world = World::new()?;
    let office = &world.office;
    let map = |code: &str| {
        office.as_user(office.admin, |tx| {
            let group = tx.find("res.groups", field("code").eq(code))?;
            let vals = vals! {
                "directory_id" => world.directory, "name" => "X", "key" => "x", "group_id" => group,
            };
            tx.create(directory::RIGHT, vals)
        })
    };
    assert!(map("base.system").is_err());
    map("hr.user")?;
    // Nor through another group, once it is in the table.
    let hidden = office.as_user(office.admin, |tx| {
        let (hr, system) = (tx.xid("group/hr.user")?, tx.xid("group/base.system")?);
        tx.set("res.groups", hr, "implied_ids", vec![Cmd::Link(system)])
    });
    assert!(refusal(hidden).starts_with("'마당 그룹'"));
    Ok(())
}

#[test]
fn what_comes_from_the_directory_is_not_changed_here() -> Res<()> {
    let world = World::new()?;
    let (kim, park) = (world.employee("kim")?, world.employee("park")?);
    let office = &world.office;
    let set = |id: i64, name: &str, value: &str| {
        office.as_user(office.hr, |tx| tx.set(employee::MODEL, id, name, value))
    };
    let refused = refusal(set(kim, "title", "사장"));
    assert!(refused.starts_with("'직책'은(는) AD에서"), "{refused}");
    // Nobody sent a title for Park, and the grade is never sent.
    set(park, "title", "주임")?;
    set(kim, "grade", "5급")?;
    let refused = refusal(office.leave_today(office.boss, kim));
    assert!(refused.contains("AD에서 바꾸면"), "{refused}");
    // The name of the department came from there as well.
    let renamed = office.as_user(office.boss, |tx| {
        let sales = tx
            .find(department::MODEL, field("name").eq("영업부"))?
            .unwrap();
        tx.set(department::MODEL, sales, "name", "판매부")
    });
    assert!(refusal(renamed).starts_with("'부서'"));
    assert_eq!(world.send()?, End::Same);
    office.act(office.admin, kim, "cut_link", vals! {})?;
    set(kim, "title", "사장")
}

#[test]
fn too_many_who_leave_wait_for_an_administrator() -> Res<()> {
    let office = Office::new()?;
    let directory = connect(&office)?;
    let mut ad = Ad::new();
    for number in 0..12 {
        ad.add_user(man(&format!("u{number}"), &format!("사원{number}")));
    }
    ad.settle(&office, directory)?;
    for number in 0..6 {
        ad.man(&format!("id-u{number}")).is_active = false;
    }
    assert_eq!(ad.send(&office, directory)?, End::Waiting);
    let first = waiting(&office)?;
    // The same again doesn't take away the page that somebody reads.
    assert_eq!(ad.send(&office, directory)?, End::Waiting);
    assert_eq!(waiting(&office)?, first);
    let working = || office.system(|tx| tx.count(employee::MODEL, employee::working()));
    assert_eq!(working()?, 12);
    on_run(&office, office.admin, "drop")?;
    assert_eq!((waiting(&office)?, working()?), (None, 12));
    // Another plan takes its place.
    ad.send(&office, directory)?;
    ad.man("id-u6").is_active = false;
    ad.send(&office, directory)?;
    approve(&office, office.admin)?;
    assert_eq!(working()?, 5);
    office.app.run(&Ctx::system(), |tx| {
        assert_eq!(tx.count(RUN, field("state").eq("applied"))?, 2);
        Ok(())
    })
}

#[test]
fn a_plan_that_is_old_is_shown_again_before_it_counts() -> Res<()> {
    let office = Office::new()?;
    let directory = connect(&office)?;
    let mut ad = Ad::new();
    ad.add_user(man("kim", "김모의"));
    ad.send(&office, directory)?;
    // In the meantime somebody makes an account with this login by hand.
    mui::testing::user(&office.app, "kim", &["base.user"])?;
    let Outcome::Notice(told) = approve(&office, office.admin)? else {
        panic!("no notice");
    };
    assert!(told.contains("다시 세웠습니다"), "{told}");
    assert!(waiting(&office)?.is_some());
    approve(&office, office.admin)?;
    office.system(|tx| {
        assert_eq!(tx.count(employee::MODEL, Domain::All)?, 0);
        Ok(())
    })
}

#[test]
fn nobody_approves_the_end_of_the_own_account() -> Res<()> {
    let office = Office::new()?;
    let directory = connect(&office)?;
    let mut ad = Ad::new();
    ad.add_user(man("root", "관리인"));
    ad.add_user(man("kim", "김모의"));
    ad.send(&office, directory)?;
    link(&office, "관리인")?;
    approve(&office, office.admin)?;
    ad.man("id-root").is_active = false;
    office.as_user(office.admin, |tx| {
        tx.set(directory::MODEL, directory, "least", 0)?;
        tx.set(directory::MODEL, directory, "percent", 0)
    })?;
    // The seeded administrator is still there.
    assert_eq!(ad.send(&office, directory)?, End::Waiting);
    let refused = refusal(approve(&office, office.admin));
    assert!(refused.contains("다른 시스템 관리자"), "{refused}");
    let first = office.system(|tx| tx.xid("base.admin"))?;
    approve(&office, first)?;
    assert!(!office.is_active(office.admin)?);
    Ok(())
}

#[test]
fn what_is_not_whole_is_thrown_away() -> Res<()> {
    let world = World::new()?;
    let (office, ad) = (&world.office, &world.ad);
    let before = world.dump()?;
    let broken = |end: End| matches!(end, End::Broken(_));
    let run = office.system(|tx| ad.post(tx, world.directory))?;
    assert!(broken(
        office.system(|tx| directory::finish(tx, run, 4, 1))?
    ));
    // It is over, and can't be finished again.
    assert!(office.system(|tx| ad.finish(tx, run)).is_err());
    // The same people under another number are twice there, under the same number once.
    let rows = Json::Arr(ad.people_rows());
    for (number, is_whole) in [(0, true), (1, false)] {
        let run = office.system(|tx| ad.post(tx, world.directory))?;
        office.system(|tx| directory::take(tx, run, Kind::People, number, &rows))?;
        assert_eq!(!broken(office.system(|tx| ad.finish(tx, run))?), is_whole);
    }
    // One that was never finished makes way.
    let lost = office.system(|tx| ad.post(tx, world.directory))?;
    assert_eq!(world.send()?, End::Same);
    office.system(|tx| {
        assert!(!tx.exists(RUN, lost)?);
        assert_eq!(tx.count("hr.sync.part", Domain::All)?, 0);
        Ok(())
    })?;
    let after = world.dump()?;
    let people = |dump: &str| {
        dump.lines()
            .filter(|line| line.starts_with("hr.employee "))
            .count()
    };
    assert_eq!(people(&before), people(&after));
    Ok(())
}

#[test]
fn nonsense_is_refused_as_it_comes() -> Res<()> {
    let world = World::new()?;
    let run = world
        .office
        .system(|tx| directory::begin(tx, world.directory))?;
    let long = "가".repeat(201);
    for text in [
        "{}".to_string(),
        r#"[{"login":"a","active":true}]"#.to_string(),
        r#"[{"id":"a","login":"a"}]"#.to_string(),
        r#"[{"id":"a","login":7,"active":true}]"#.to_string(),
        format!(r#"[{{"id":"a","login":"a","active":true,"name":"{long}"}}]"#),
    ] {
        let rows = Json::parse(&text)?;
        let taken = world
            .office
            .system(|tx| directory::take(tx, run, Kind::People, 0, &rows));
        assert!(taken.is_err(), "{text}");
    }
    let rows = Json::parse(r#"[{"id":"a"}]"#)?;
    let taken = world
        .office
        .system(|tx| directory::take(tx, run, Kind::Groups, 0, &rows));
    assert!(taken.is_err());
    Ok(())
}

#[test]
fn a_preview_changes_nothing() -> Res<()> {
    let mut world = World::new()?;
    world.ad.man("id-kim").is_active = false;
    let run = world
        .office
        .system(|tx| world.ad.post(tx, world.directory))?;
    let lines = world
        .office
        .system(|tx| directory::preview(tx, run, 3, 1))?;
    assert_eq!(lines, ["김모의: 퇴사, 계정 'kim'을 막음"]);
    assert_eq!(world.text("kim", "state")?, "working");
    assert_eq!(
        world
            .office
            .system(|tx| tx.count(RUN, field("id").eq(run)))?,
        0
    );
    Ok(())
}

#[test]
fn a_company_of_the_directory_is_one_of_ours() -> Res<()> {
    let mut world = World::new()?;
    let other = world.office.second_company()?;
    world
        .ad
        .add_user(man("choi", "최모의").with("company", "다른 회사"));
    world
        .ad
        .add(man("jung", "정모의").with("company", "모르는 회사"));
    assert_eq!(world.send()?, End::Applied);
    let choi = world.employee("choi")?;
    world.office.system(|tx| {
        assert_eq!(tx.link(employee::MODEL, choi, "company_id")?, Some(other));
        assert_eq!(tx.count(employee::MODEL, field("name").eq("정모의"))?, 0);
        Ok(())
    })?;
    let (_, reason) = told(&world.office, "정모의")?;
    assert!(reason.contains("'모르는 회사'"), "{reason}");
    Ok(())
}
